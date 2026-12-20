#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragOutcome {
    Copy,
    Move,
    None,
}

#[cfg(windows)]
mod imp {
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;

    use windows::core::{implement, BOOL, PCWSTR};
    use windows::Win32::Foundation::{
        DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK,
    };
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, OleUninitialize, DROPEFFECT,
        DROPEFFECT_COPY, DROPEFFECT_MOVE,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        BHID_DataObject, ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists,
    };

    #[implement(IDropSource)]
    struct FileDropSource;

    #[allow(non_snake_case)]
    impl IDropSource_Impl for FileDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> windows::core::HRESULT {
            if fescapepressed.as_bool() {
                DRAGDROP_S_CANCEL
            } else if (grfkeystate & MK_LBUTTON) == MODIFIERKEYS_FLAGS(0) {
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> windows::core::HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    unsafe fn shell_data_object(paths: &[PathBuf]) -> Option<IDataObject> {
        let mut pidls: Vec<*const ITEMIDLIST> = Vec::with_capacity(paths.len());
        for path in paths {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
            let pidl = ILCreateFromPathW(PCWSTR::from_raw(wide.as_ptr()));
            if pidl.is_null() {
                break;
            }
            pidls.push(pidl as *const ITEMIDLIST);
        }
        let result = if pidls.len() == paths.len() && !pidls.is_empty() {
            SHCreateShellItemArrayFromIDLists(&pidls).ok().and_then(|array| {
                let object: windows::core::Result<IDataObject> =
                    array.BindToHandler(None, &BHID_DataObject);
                object.ok()
            })
        } else {
            None
        };
        for pidl in pidls {
            ILFree(Some(pidl));
        }
        result
    }

    pub fn drag_files(
        _hwnd: Option<isize>,
        paths: &[PathBuf],
    ) -> crate::ole_drag::DragOutcome {
        let existing: Vec<PathBuf> = paths
            .iter()
            .filter(|path| path.exists())
            .cloned()
            .collect();
        if existing.is_empty() {
            return crate::ole_drag::DragOutcome::None;
        }
        let initialized = unsafe { OleInitialize(None) }.is_ok();
        let outcome = unsafe {
            let Some(data_object) = shell_data_object(&existing) else {
                return crate::ole_drag::DragOutcome::None;
            };
            let drop_source: IDropSource = FileDropSource.into();
            let allowed = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0);
            let mut effect = DROPEFFECT(0);
            let result = DoDragDrop(&data_object, &drop_source, allowed, &mut effect);
            if result == DRAGDROP_S_DROP {
                if effect.0 & DROPEFFECT_MOVE.0 != 0 {
                    crate::ole_drag::DragOutcome::Move
                } else if effect.0 & DROPEFFECT_COPY.0 != 0 {
                    crate::ole_drag::DragOutcome::Copy
                } else {
                    crate::ole_drag::DragOutcome::None
                }
            } else {
                crate::ole_drag::DragOutcome::None
            }
        };
        if initialized {
            unsafe {
                OleUninitialize();
            }
        }
        outcome
    }

}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    pub fn drag_files(
        _hwnd: Option<isize>,
        _paths: &[PathBuf],
    ) -> crate::ole_drag::DragOutcome {
        crate::ole_drag::DragOutcome::None
    }
}

pub use imp::drag_files;


