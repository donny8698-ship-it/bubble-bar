//! Windows' own message window, with buttons that say what they do.
use bubble_bar::win::util::wide;
use windows::{Win32::{UI::{Controls::*, WindowsAndMessaging::*}}, core::*};

pub struct Answer { /** Which button, counted from 0; the last one when the window was closed. */ pub button: usize, pub ticked: bool }

pub fn ask(title: &str, head: &str, text: &str, buttons: &[&str], tick: Option<&str>) -> Answer {
    let (title, head, text) = (wide(title), wide(head), wide(text));
    let names: Vec<Vec<u16>> = buttons.iter().map(|b| wide(b)).collect();
    let list: Vec<TASKDIALOG_BUTTON> = names.iter().enumerate().map(|(i, n)| TASKDIALOG_BUTTON { nButtonID: 100 + i as i32, pszButtonText: PCWSTR(n.as_ptr()) }).collect();
    let tick = tick.map(wide);
    let last = buttons.len() - 1;
    unsafe {
        let me = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        let c = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: me.into(),
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            // the program's own icon
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: PCWSTR(std::ptr::without_provenance(1)) },
            pszMainInstruction: PCWSTR(head.as_ptr()),
            pszContent: PCWSTR(text.as_ptr()),
            cButtons: list.len() as u32,
            pButtons: list.as_ptr(),
            nDefaultButton: 100,
            pszVerificationText: tick.as_ref().map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr())),
            ..Default::default()
        };
        let (mut b, mut on) = (0, BOOL(0));
        if TaskDialogIndirect(&c, Some(&mut b), None, Some(&mut on)).is_err() {
            // never go ahead without an answer
            MessageBoxW(None, PCWSTR(text.as_ptr()), PCWSTR(head.as_ptr()), MB_OK);
            return Answer { button: last, ticked: false };
        }
        Answer { button: if b >= 100 { (b - 100) as usize } else { last }, ticked: on.as_bool() }
    }
}
