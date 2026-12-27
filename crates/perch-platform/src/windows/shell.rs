use std::path::PathBuf;

use perch_core::Result;
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, RPC_E_CHANGED_MODE},
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
            CoUninitialize,
        },
        UI::{
            Shell::{
                BHID_EnumItems, Common::ITEMIDLIST, FOLDERID_AppsFolder, IEnumShellItems, ILFree,
                IShellItem, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST,
                SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHGetKnownFolderItem,
                SHOpenFolderAndSelectItems, SHParseDisplayName, SIGDN, SIGDN_NORMALDISPLAY,
                SIGDN_PARENTRELATIVEPARSING, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{App, failed};

/// Initialises COM on this thread for as long as the value lives.
pub(super) struct Com(bool);

impl Com {
    pub(super) fn new() -> Self {
        // SAFETY: every successful call is balanced by the one in `drop`, on the same thread,
        // because the type is never sent elsewhere.
        let result =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        // "Changed mode" means COM is already running here in another mode, which also works for us.
        debug_assert!(result.is_ok() || result == RPC_E_CHANGED_MODE);
        Self(result.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful call in `new`.
            unsafe { CoUninitialize() };
        }
    }
}

/// A shell item ID list that frees itself.
struct ItemId(*mut ITEMIDLIST);

impl ItemId {
    fn parse(name: &str) -> windows::core::Result<Self> {
        let mut list = std::ptr::null_mut();
        // SAFETY: the string and `list` outlive the call; on success we own the list.
        unsafe { SHParseDisplayName(&HSTRING::from(name), None, &raw mut list, 0, None)? };
        Ok(Self(list))
    }
}

impl Drop for ItemId {
    fn drop(&mut self) {
        // SAFETY: the list came from `SHParseDisplayName` and is freed once.
        unsafe { ILFree(Some(self.0)) };
    }
}

fn execute(info: &mut SHELLEXECUTEINFOW) -> Result<()> {
    info.cbSize = u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or_default();
    // Errors are returned to us instead of being shown by Windows.
    info.fMask |= SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    info.nShow = SW_SHOWNORMAL.0;
    // SAFETY: the callers keep every pointer in `info` alive until this returns.
    match unsafe { ShellExecuteExW(info) } {
        // The user answered "No" to the administrator prompt.
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(()),
        other => other.map_err(|e| failed("Windows cannot open this", e.message())),
    }
}

/// Opens a file, folder or web address with its default program.
pub fn open(target: &str) -> Result<()> {
    let _com = Com::new();
    let target = HSTRING::from(target);
    execute(&mut SHELLEXECUTEINFOW {
        lpFile: PCWSTR(target.as_ptr()),
        ..Default::default()
    })
}

pub fn launch_app(target: &str, admin: bool) -> Result<()> {
    let _com = Com::new();
    let id = ItemId::parse(target)
        .map_err(|e| failed("This app is no longer installed", e.message()))?;
    execute(&mut SHELLEXECUTEINFOW {
        fMask: SEE_MASK_INVOKEIDLIST,
        lpIDList: id.0.cast(),
        lpVerb: if admin { w!("runas") } else { PCWSTR::null() },
        ..Default::default()
    })
}

/// Shows a file in Explorer.
pub fn reveal(path: &str) -> Result<()> {
    let _com = Com::new();
    let id = ItemId::parse(path).map_err(|e| failed("Cannot find this file", e.message()))?;
    // SAFETY: `id` is a valid list that outlives the call.
    unsafe { SHOpenFolderAndSelectItems(id.0, None, 0) }
        .map_err(|e| failed("Cannot show this file", e.message()))
}

fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: on success we own a terminated string, which is copied and then freed once.
    unsafe {
        let name = item.GetDisplayName(kind).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        text
    }
}

/// Everything in the Start menu's app list: desktop and Store apps alike.
#[must_use]
pub fn apps() -> Vec<App> {
    let _com = Com::new();
    list_apps()
        .inspect_err(|e| log::error!("cannot list applications: {e}"))
        .unwrap_or_default()
}

fn list_apps() -> windows::core::Result<Vec<App>> {
    // SAFETY: the GUIDs are constants matching the requested interfaces.
    let items: IEnumShellItems = unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        folder.BindToHandler(None, &BHID_EnumItems)?
    };
    let mut apps = Vec::new();
    loop {
        let mut next = [None];
        // SAFETY: `next` has room for the one item its length announces.
        unsafe { items.Next(&mut next, None)? };
        let [Some(item)] = next else {
            return Ok(apps);
        };
        if let (Some(name), Some(id)) = (
            display_name(&item, SIGDN_NORMALDISPLAY),
            display_name(&item, SIGDN_PARENTRELATIVEPARSING),
        ) {
            apps.push(App {
                name,
                target: format!("shell:AppsFolder\\{id}"),
            });
        }
    }
}

/// Profile folders of Chromium browsers.
#[must_use]
pub fn browser_folders() -> Vec<PathBuf> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    [
        "Google/Chrome",
        "Microsoft/Edge",
        "BraveSoftware/Brave-Browser",
    ]
    .map(|b| local.join(b).join("User Data"))
    .into()
}
