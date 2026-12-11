//! The data object [`super::paste_clipboard_on_folder`] hands to the shell (#678).

#![expect(
    clippy::inline_always,
    clippy::ref_as_ptr,
    reason = "the macro-generated COM code trips these pedantic lints"
)]

use windows::Win32::Foundation::{DV_E_FORMATETC, GlobalFree, S_OK};
use windows::Win32::System::Com::{
    FORMATETC, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA,
    STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::UI::Shell::{FOF_NOCONFIRMMKDIR, FOF_RENAMEONCOLLISION, FOF_SILENT};
use windows::core::{BOOL, HRESULT, Ref, implement, w};

/// The `FileOpFlags` the shell's copy of a [`PasteData`] runs with: no progress window, a taken
/// name gets a new one. Errors are still shown: the shell's copy has no other way to tell them.
const PASTE_FLAGS: u32 = FOF_SILENT.0 | FOF_NOCONFIRMMKDIR.0 | FOF_RENAMEONCOLLISION.0;

/// A data object as [`super::paste_clipboard_on_folder`] hands it to the shell: every call goes
/// to `inner`, except `FileOpFlags`, the flags the shell's copy is to run with
/// ([`PASTE_FLAGS`]). Only `IDataObject`: without `IDataObjectAsyncCapability` the shell copies
/// within its `Drop`. Not agile: `inner`, the clipboard's, belongs to the thread that got it.
#[implement(IDataObject, Agile = false)]
pub(super) struct PasteData {
    pub(super) inner: IDataObject,
}

fn file_op_flags_format() -> u16 {
    // SAFETY: a constant, NUL-terminated name.
    u16::try_from(unsafe { RegisterClipboardFormatW(w!("FileOpFlags")) }).unwrap_or(0)
}

impl IDataObject_Impl for PasteData_Impl {
    fn GetData(&self, format: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
        // SAFETY: the caller passes a valid FORMATETC.
        let asked = unsafe { &*format };
        if asked.cfFormat != file_op_flags_format() || asked.tymed & TYMED_HGLOBAL.0 as u32 == 0 {
            // SAFETY: the caller's FORMATETC, passed on.
            return unsafe { self.inner.GetData(format) };
        }
        // SAFETY: a new block of four bytes, freed by whoever takes the medium.
        let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, size_of::<u32>()) }?;
        // SAFETY: the block was just made; unlocked below.
        let at = unsafe { GlobalLock(global) }.cast::<u32>();
        if at.is_null() {
            // SAFETY: made above, never handed on.
            let _ = unsafe { GlobalFree(Some(global)) };
            return Err(DV_E_FORMATETC.into());
        }
        // SAFETY: the block is locked and holds four bytes.
        unsafe { at.write_unaligned(PASTE_FLAGS) };
        // The last unlock reports itself as a failure (zero with NO_ERROR): nothing to check.
        // SAFETY: pairs with the GlobalLock above.
        let _ = unsafe { GlobalUnlock(global) };
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: global },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(
        &self,
        format: *const FORMATETC,
        medium: *mut STGMEDIUM,
    ) -> windows::core::Result<()> {
        // SAFETY: the caller's arguments, passed on.
        unsafe { self.inner.GetDataHere(format, medium) }
    }

    fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
        // SAFETY: the caller passes a valid FORMATETC.
        if unsafe { &*format }.cfFormat == file_op_flags_format() {
            return S_OK;
        }
        // SAFETY: the caller's FORMATETC, passed on.
        unsafe { self.inner.QueryGetData(format) }
    }

    fn GetCanonicalFormatEtc(&self, format: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        // SAFETY: the caller's arguments, passed on.
        unsafe { self.inner.GetCanonicalFormatEtc(format, out) }
    }

    fn SetData(
        &self,
        format: *const FORMATETC,
        medium: *const STGMEDIUM,
        release: BOOL,
    ) -> windows::core::Result<()> {
        // SAFETY: the caller's arguments, passed on.
        unsafe { self.inner.SetData(format, medium, release.as_bool()) }
    }

    fn EnumFormatEtc(&self, direction: u32) -> windows::core::Result<IEnumFORMATETC> {
        // SAFETY: plain call, passed on.
        unsafe { self.inner.EnumFormatEtc(direction) }
    }

    fn DAdvise(
        &self,
        format: *const FORMATETC,
        advf: u32,
        sink: Ref<IAdviseSink>,
    ) -> windows::core::Result<u32> {
        // SAFETY: the caller's arguments, passed on.
        unsafe { self.inner.DAdvise(format, advf, sink.as_ref()) }
    }

    fn DUnadvise(&self, connection: u32) -> windows::core::Result<()> {
        // SAFETY: plain call, passed on.
        unsafe { self.inner.DUnadvise(connection) }
    }

    fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
        // SAFETY: plain call, passed on.
        unsafe { self.inner.EnumDAdvise() }
    }
}
