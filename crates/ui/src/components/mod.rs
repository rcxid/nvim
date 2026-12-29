//! Reusable Neovim TUI components built on `layout` and `renderer`.

pub mod confirm;
pub mod input;
pub mod keymap_capture;
pub mod list_editor;
pub mod menu;
pub mod multi_select;
pub mod number_picker;
pub mod paged_list;
pub mod popup;
pub mod preview;
pub mod toast;

pub use confirm::{Confirm, ConfirmOpts};
pub use input::{Input, InputOpts};
pub use keymap_capture::{KeymapCapture, KeymapCaptureOpts};
pub use list_editor::{ListEditor, ListEditorOpts};
pub use menu::{Menu, MenuOpts};
pub use multi_select::{MultiSelect, MultiSelectItem, MultiSelectOpts};
pub use number_picker::{NumberPicker, NumberPickerOpts};
pub use paged_list::{
    DEFAULT_LIST_WIDTH, DEFAULT_PAGE_SIZE, PageRange, PagedCursor, PagedGeom, PagedList,
    PagedListOpts, clamp_cursor, compute_paged_geom, paginate, render_paged_frame, step_page,
    step_selection, truncate_ellipsis,
};
pub use popup::{Popup, PopupOpts, viewport_rect};
pub use preview::{Preview, PreviewOpts};
pub use toast::{Toast, ToastHandle, ToastLevel, ToastOpts, ToastPosition, format_progress_bar};
