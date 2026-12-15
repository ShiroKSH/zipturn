use anyhow::{Result, ensure};
use std::path::PathBuf;
use windows::{
    Win32::{
        System::{
            Com::{CoTaskMemFree, IDataObject},
            Ole::{DROPEFFECT_COPY, OleSetClipboard},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, GetCapture, ReleaseCapture, VK_LBUTTON},
            Shell::{
                BHID_DataObject, Common::ITEMIDLIST, IDataObjectAsyncCapability,
                SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName,
            },
        },
    },
    core::{HSTRING, Interface},
};

struct ItemId(*mut ITEMIDLIST);
impl Drop for ItemId {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

// Let the Shell supply CF_HDROP, Unicode PIDLs and the usual Explorer drag image.
fn data_object(paths: &[PathBuf]) -> Result<IDataObject> {
    ensure!(!paths.is_empty(), "Nothing to drag");
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        ensure!(path.is_absolute(), "Expected an absolute path");
        let p = HSTRING::from(path.as_os_str());
        let mut id = std::ptr::null_mut();
        unsafe {
            SHParseDisplayName(&p, None, &mut id, 0, None)?;
        }
        items.push(ItemId(id));
    }
    let raw = items.iter().map(|p| p.0.cast_const()).collect::<Vec<_>>();
    unsafe {
        let array = SHCreateShellItemArrayFromIDLists(&raw)?;
        let data: IDataObject = array.BindToHandler(None, &BHID_DataObject)?;
        if let Ok(async_data) = data.cast::<IDataObjectAsyncCapability>() {
            async_data.SetAsyncMode(false)?;
        }
        Ok(data)
    }
}

pub enum Status {
    Cancelled,
    Released,
    Sent,
}

pub fn start(paths: &[PathBuf], clipboard: bool) -> Result<Status> {
    // GPUI initializes OLE on the foreground thread. Its input handler must have
    // returned before the nested Shell message loop can start.
    let data = data_object(paths)?;
    unsafe {
        if clipboard {
            OleSetClipboard(&data)?;
            return Ok(Status::Sent);
        }
        let source = GetCapture();
        if GetAsyncKeyState(i32::from(VK_LBUTTON.0)) >= 0 {
            return Ok(Status::Released);
        }
        if !source.is_invalid() {
            let _ = ReleaseCapture();
        }
        let effect = SHDoDragDrop(
            (!source.is_invalid()).then_some(source),
            &data,
            None,
            DROPEFFECT_COPY,
        )?;
        Ok(if effect.0 == 0 {
            Status::Cancelled
        } else {
            Status::Sent
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::OsString, fs, os::windows::ffi::OsStringExt};
    use windows::Win32::{
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::{CF_HDROP, OleInitialize, OleUninitialize, ReleaseStgMedium},
        },
        UI::Shell::{DragQueryFileW, HDROP},
    };
    #[test]
    fn explorer_folder_accepts_selected_archive_items() -> Result<()> {
        use crate::{
            entities::Archive,
            features::{Plan, create, drag, listing::Listing},
            shared::{Job, Lang},
        };
        use std::sync::Arc;
        use windows::Win32::{
            System::{
                Ole::IDropTarget,
                SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
            },
            UI::Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName},
        };
        let root = tempfile::tempdir()?;
        let source = root.path().join("source");
        fs::create_dir_all(source.join("Планы/май"))?;
        fs::write(source.join("Планы/май/план.txt"), "день один")?;
        fs::write(source.join("Первый.txt"), "отчёт")?;
        fs::write(source.join("Второй.txt"), "не выбран")?;
        let dest = root.path().join("destination");
        fs::create_dir(&dest)?;
        let file = root.path().join("example.zip");
        let job = Job::new(Lang::Ru);
        create(&[source], &file, &job)?;
        let original = fs::read(&file)?;
        let archive = Arc::new(Archive::open(&file, &job)?);
        let plan = Plan::scan(&archive, root.path().join("out"), &job)?;
        let mut view = Listing::new(archive.clone(), Arc::new(plan));
        let folder = view.rows.iter().position(|row| row.is_dir()).unwrap();
        let other = view
            .rows
            .iter()
            .position(|row| archive.items[row.id].path == "Первый.txt")
            .unwrap();
        view.mark_row(folder, true);
        view.mark_row(other, false);
        let staging = drag::prepare(
            &archive,
            drag::Selection::from_view(&view, folder).unwrap(),
            &job,
        )?;
        unsafe {
            OleInitialize(None)?;
            let target: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(dest.as_os_str()), None)?;
            let receiver: IDropTarget = target.BindToHandler(None, &BHID_SFUIObject)?;
            let data = data_object(&staging.paths)?;
            let mut effect = DROPEFFECT_COPY;
            receiver.DragEnter(&data, MK_LBUTTON, Default::default(), &mut effect)?;
            ensure!(effect == DROPEFFECT_COPY, "No copy effect");
            receiver.DragOver(MK_LBUTTON, Default::default(), &mut effect)?;
            receiver.Drop(
                &data,
                MODIFIERKEYS_FLAGS(0),
                Default::default(),
                &mut effect,
            )?;
            drop(receiver);
            drop(target);
            drop(data);
            OleUninitialize();
        }
        assert_eq!(
            fs::read_to_string(dest.join("Планы/май/план.txt"))?,
            "день один"
        );
        assert_eq!(fs::read_to_string(dest.join("Первый.txt"))?, "отчёт");
        assert!(!dest.join("Второй.txt").exists());
        assert_eq!(fs::read(file)?, original);
        Ok(())
    }
    #[test]
    fn shell_offers_real_files_and_folders_as_hdrop() -> Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("Отчёт 01.txt");
        let dir = root.path().join("Картины");
        fs::write(&file, b"sample")?;
        fs::create_dir(&dir)?;
        let paths = [file, dir];
        unsafe {
            OleInitialize(None)?;
            let data = data_object(&paths)?;
            let fmt = FORMATETC {
                cfFormat: CF_HDROP.0,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as _,
            };
            data.QueryGetData(&fmt).ok()?;
            let mut raw = data.GetData(&fmt)?;
            let hdrop = HDROP(raw.u.hGlobal.0);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut result = Vec::new();
            for index in 0..count {
                let mut buf = vec![0u16; DragQueryFileW(hdrop, index, None) as usize + 1];
                let len = DragQueryFileW(hdrop, index, Some(&mut buf));
                result.push(PathBuf::from(OsString::from_wide(&buf[..len as usize])));
            }
            ReleaseStgMedium(&mut raw);
            drop(data);
            OleUninitialize();
            assert_eq!(result.len(), paths.len());
            for (received, expected) in result.iter().zip(&paths) {
                // Explorer expands 8.3 aliases that can appear in the Windows temp path.
                assert_eq!(received.file_name(), expected.file_name());
                assert_eq!(fs::canonicalize(received)?, fs::canonicalize(expected)?);
            }
        }
        Ok(())
    }
}
