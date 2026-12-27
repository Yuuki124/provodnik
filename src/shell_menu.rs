#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};

    use windows::core::{w, Interface, PCSTR, PCWSTR};
    use windows::Win32::UI::Controls::SetWindowTheme;
    use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::IBindCtx;
    use windows::Win32::UI::Shell::{
        IContextMenu, IContextMenu2, IContextMenu3, IShellFolder,
        CMINVOKECOMMANDINFO, CMF_EXPLORE, CMF_NORMAL, ILFindLastID, ILFree,
        SHBindToParent, SHParseDisplayName,
    };
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DestroyWindow, GetCursorPos, InsertMenuW, RegisterClassW, TrackPopupMenuEx,
        MF_BYPOSITION, MF_SEPARATOR, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    thread_local! {
        static MENU3: RefCell<Option<IContextMenu3>> = const { RefCell::new(None) };
        static MENU2: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
    }

    static DARK_MODE: AtomicBool = AtomicBool::new(true);

    fn uxtheme_proc(ordinal: usize) -> *const std::ffi::c_void {
        use std::ffi::c_void;

        #[link(name = "kernel32")]
        extern "system" {
            fn LoadLibraryW(name: *const u16) -> *mut c_void;
            fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        }

        unsafe {
            let name: Vec<u16> = "uxtheme.dll".encode_utf16().chain(Some(0)).collect();
            let module = LoadLibraryW(name.as_ptr());
            if module.is_null() {
                return ptr::null();
            }
            GetProcAddress(module, ordinal as *const u8) as *const c_void
        }
    }

    unsafe fn allow_dark_mode_for_window(hwnd: HWND, allow: bool) {
        let proc = uxtheme_proc(133);
        if !proc.is_null() {
            let allow_dark: extern "system" fn(HWND, bool) -> bool = unsafe {
                std::mem::transmute(proc)
            };
            let _ = allow_dark(hwnd, allow);
        }
    }

    struct MenuOwner(HWND);

    impl Drop for MenuOwner {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    unsafe extern "system" fn menu_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if matches!(msg, 0x0117 | 0x002B | 0x002C | 0x0120) {
            let handled = MENU3.with(|cell| {
                let borrow = cell.borrow();
                if let Some(menu) = borrow.as_ref() {
                    let mut result = LRESULT(0);
                    if unsafe {
                        menu.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result))
                    }
                    .is_ok()
                    {
                        return Some(result);
                    }
                }
                None
            });
            if let Some(result) = handled {
                return result;
            }
            let handled2 = MENU2.with(|cell| {
                let borrow = cell.borrow();
                if let Some(menu) = borrow.as_ref() {
                    unsafe { menu.HandleMenuMsg(msg, wparam, lparam) }.is_ok()
                } else {
                    false
                }
            });
            if handled2 {
                return LRESULT(0);
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn create_owner() -> Option<MenuOwner> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(menu_wndproc),
                hInstance: instance.into(),
                lpszClassName: w!("ProvodnikShellMenuOwner"),
                ..Default::default()
            };
            let _ = RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("ProvodnikShellMenuOwner"),
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ok()?;
            allow_dark_mode_for_window(hwnd, DARK_MODE.load(Ordering::Relaxed));
            let _ = SetWindowTheme(hwnd, w!("Explorer"), None);
            Some(MenuOwner(hwnd))
        }
    }

    unsafe fn parse_pidl(path: &Path) -> Option<*mut ITEMIDLIST> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut pidl = ptr::null_mut();
        let result: windows::core::Result<()> = SHParseDisplayName(
            PCWSTR::from_raw(wide.as_ptr()),
            None::<&IBindCtx>,
            &mut pidl,
            0,
            None,
        );
        result.ok()?;
        if pidl.is_null() {
            None
        } else {
            Some(pidl)
        }
    }

    unsafe fn items_context_menu(
        hwnd: HWND,
        paths: &[PathBuf],
    ) -> Option<(IContextMenu, Vec<*mut ITEMIDLIST>)> {
        let mut full_pidls = Vec::with_capacity(paths.len());
        for path in paths {
            match parse_pidl(path) {
                Some(pidl) => full_pidls.push(pidl),
                None => {
                    for pidl in &full_pidls {
                        ILFree(Some(*pidl as *const ITEMIDLIST));
                    }
                    return None;
                }
            }
        }
        let mut first_child = ptr::null_mut();
        let parent: windows::core::Result<IShellFolder> =
            SHBindToParent(full_pidls[0] as *const ITEMIDLIST, Some(&mut first_child));
        let Ok(parent) = parent else {
            for pidl in &full_pidls {
                ILFree(Some(*pidl as *const ITEMIDLIST));
            }
            return None;
        };
        let mut children: Vec<*const ITEMIDLIST> = Vec::with_capacity(full_pidls.len());
        children.push(first_child as *const ITEMIDLIST);
        for pidl in full_pidls.iter().skip(1) {
            let child = ILFindLastID(*pidl as *const ITEMIDLIST);
            if child.is_null() {
                for full in &full_pidls {
                    ILFree(Some(*full as *const ITEMIDLIST));
                }
                return None;
            }
            children.push(child as *const ITEMIDLIST);
        }
        let menu_result: windows::core::Result<IContextMenu> =
            parent.GetUIObjectOf(hwnd, &children, None);
        match menu_result {
            Ok(menu) => Some((menu, full_pidls)),
            Err(_) => {
                for pidl in &full_pidls {
                    ILFree(Some(*pidl as *const ITEMIDLIST));
                }
                None
            }
        }
    }

    unsafe fn background_context_menu(
        hwnd: HWND,
        folder_path: &Path,
    ) -> Option<(IContextMenu, Vec<*mut ITEMIDLIST>)> {
        let pidl = parse_pidl(folder_path)?;
        let mut child = ptr::null_mut();
        let parent: windows::core::Result<IShellFolder> =
            SHBindToParent(pidl as *const ITEMIDLIST, Some(&mut child));
        let result = (|| {
            let parent = parent.ok()?;
            let folder_result: windows::core::Result<IShellFolder> =
                parent.BindToObject(child, None);
            let folder = folder_result.ok()?;
            let menu_result: windows::core::Result<IContextMenu> =
                folder.CreateViewObject(hwnd);
            let menu = menu_result.ok()?;
            Some(menu)
        })();
        match result {
            Some(menu) => Some((menu, vec![pidl])),
            None => {
                ILFree(Some(pidl as *const ITEMIDLIST));
                None
            }
        }
    }

    unsafe fn run_menu(
        owner: &MenuOwner,
        menu: IContextMenu,
        custom: &[(u32, String)],
    ) -> Option<u32> {
        let popup = CreatePopupMenu().ok()?;
        let hr = menu.QueryContextMenu(
            popup,
            0,
            1,
            0x7FFF,
            CMF_NORMAL | CMF_EXPLORE,
        );
        if hr.is_err() {
            let _ = DestroyMenu(popup);
            return None;
        }
        if !custom.is_empty() {
            let _ = InsertMenuW(popup, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            for (id, label) in custom.iter().rev() {
                let wide: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
                let _ = InsertMenuW(
                    popup,
                    0,
                    MF_BYPOSITION | MF_STRING,
                    *id as usize,
                    PCWSTR::from_raw(wide.as_ptr()),
                );
            }
        }
        MENU3.with(|cell| *cell.borrow_mut() = menu.cast::<IContextMenu3>().ok());
        MENU2.with(|cell| *cell.borrow_mut() = menu.cast::<IContextMenu2>().ok());
        let mut point = windows::Win32::Foundation::POINT::default();
        let _ = GetCursorPos(&mut point);
        let selected = TrackPopupMenuEx(
            popup,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            point.x,
            point.y,
            owner.0,
            None,
        );
        let selected = selected.0 as u32;
        MENU3.with(|cell| *cell.borrow_mut() = None);
        MENU2.with(|cell| *cell.borrow_mut() = None);
        let _ = DestroyMenu(popup);
        if selected == 0 {
            return None;
        }
        if selected >= 0x8000 {
            return Some(selected);
        }
        let offset = selected.saturating_sub(1);
        let verb = PCSTR(offset as usize as *const u8);
        let info = CMINVOKECOMMANDINFO {
            cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
            fMask: 0,
            hwnd: owner.0,
            lpVerb: verb,
            lpParameters: PCSTR(ptr::null()),
            lpDirectory: PCSTR(ptr::null()),
            nShow: 1,
            dwHotKey: 0,
            hIcon: HANDLE(ptr::null_mut()),
        };
        let _ = menu.InvokeCommand(&info);
        None
    }

    pub fn show_items_menu(
        hwnd: isize,
        paths: &[PathBuf],
        custom: &[(u32, String)],
    ) -> Option<u32> {
        if paths.is_empty() || hwnd == 0 {
            return None;
        }
        let owner = create_owner()?;
        unsafe {
            let (menu, pidls) = items_context_menu(owner.0, paths)?;
            let result = run_menu(&owner, menu, custom);
            for pidl in pidls {
                ILFree(Some(pidl as *const ITEMIDLIST));
            }
            let _ = HWND(hwnd as *mut std::ffi::c_void);
            result
        }
    }

    pub fn show_background_menu(
        hwnd: isize,
        folder: &Path,
        custom: &[(u32, String)],
    ) -> Option<u32> {
        if hwnd == 0 || !folder.is_dir() {
            return None;
        }
        let owner = create_owner()?;
        unsafe {
            let (menu, pidls) = background_context_menu(owner.0, folder)?;
            let result = run_menu(&owner, menu, custom);
            for pidl in pidls {
                ILFree(Some(pidl as *const ITEMIDLIST));
            }
            result
        }
    }

    pub fn show_object_properties(hwnd: isize, path: &Path) {
        use windows::Win32::UI::Shell::{SHObjectProperties, SHOP_FILEPATH};
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let _ = SHObjectProperties(
                Some(HWND(hwnd as *mut std::ffi::c_void)),
                SHOP_FILEPATH,
                PCWSTR::from_raw(wide.as_ptr()),
                PCWSTR::null(),
            );
        }
    }

    pub fn share_folder(hwnd: isize, path: &Path) -> bool {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "Windows.Share".encode_utf16().chain(Some(0)).collect();
        let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                Some(HWND(hwnd as *mut std::ffi::c_void)),
                PCWSTR::from_raw(verb.as_ptr()),
                PCWSTR::from_raw(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        result.0 as isize > 32
    }

    pub fn open_shell_path(location: &str) -> bool {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        let file: Vec<u16> = location.encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR::from_raw(verb.as_ptr()),
                PCWSTR::from_raw(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        result.0 as isize > 32
    }

    pub fn show_shell_properties(location: &str) -> bool {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "properties".encode_utf16().chain(Some(0)).collect();
        let file: Vec<u16> = location.encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR::from_raw(verb.as_ptr()),
                PCWSTR::from_raw(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        result.0 as isize > 32
    }

    pub fn set_dark_theme(dark: bool) {
        use std::sync::atomic::AtomicI32;

        static LAST_MODE: AtomicI32 = AtomicI32::new(-1);
        // uxtheme!SetPreferredAppMode: 1 = AllowDark, 2 = ForceDark, 3 = ForceLight
        let mode = if dark { 2 } else { 3 };
        DARK_MODE.store(dark, Ordering::Relaxed);
        if LAST_MODE.swap(mode, Ordering::Relaxed) == mode {
            return;
        }
        unsafe {
            // Ordinal 135 — SetPreferredAppMode, 136 — FlushMenuThemes,
            // 104 — RefreshImmersiveColorPolicyState.
            let set_mode = uxtheme_proc(135);
            if !set_mode.is_null() {
                let set_mode: extern "system" fn(i32) -> i32 =
                    std::mem::transmute(set_mode);
                let _ = set_mode(mode);
            }
            let refresh = uxtheme_proc(104);
            if !refresh.is_null() {
                let refresh: extern "system" fn() = std::mem::transmute(refresh);
                refresh();
            }
            let flush = uxtheme_proc(136);
            if !flush.is_null() {
                let flush: extern "system" fn() = std::mem::transmute(flush);
                flush();
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::{Path, PathBuf};

    pub fn show_items_menu(
        _hwnd: isize,
        _paths: &[PathBuf],
        _custom: &[(u32, String)],
    ) -> Option<u32> {
        None
    }
    pub fn show_background_menu(
        _hwnd: isize,
        _folder: &Path,
        _custom: &[(u32, String)],
    ) -> Option<u32> {
        None
    }
    pub fn show_object_properties(_hwnd: isize, _path: &Path) {}
    pub fn share_folder(_hwnd: isize, _path: &Path) -> bool {
        false
    }
    pub fn open_shell_path(_location: &str) -> bool {
        false
    }
    pub fn show_shell_properties(_location: &str) -> bool {
        false
    }
    pub fn set_dark_theme(_dark: bool) {}
}

pub use imp::{
    open_shell_path, set_dark_theme, share_folder, show_background_menu, show_items_menu,
    show_object_properties, show_shell_properties,
};
