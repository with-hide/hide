//! An HTML file of a checkout has one View, its page or its source (operator
//! decision 2026-12-04): every open of the file shows its page
//! (`view_layout::page_of_file`), an open that asks for its source shows its
//! text, and the View's switch turns the one tab between the two in place,
//! where it stands, focused, with the openers it had.

use serde::Deserialize;

use super::view_areas::{LayoutRefusal, ViewWorkspace};
use super::workspace_view::WorkspaceKey;
use super::*;
use crate::view_feedback::OpenedBy;
use crate::view_layout::{Display, DisplayKind, LayoutError, ViewOrigin};
use crate::workspace_views::Place;

/// What a View of an HTML file shows.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum HtmlForm {
    Page,
    Source,
}

/// `view_show_as`: the View `display_id` of `workspace` shows its HTML file
/// as `form`, in place.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ViewShowAsPayload {
    pub(super) workspace: ViewWorkspace,
    pub(super) display_id: String,
    pub(super) form: HtmlForm,
}

pub(super) const UNSAVED_SOURCE: &str = "view.source_unsaved";
const UNSAVED_MESSAGE: &str = "Save the source first: its page shows the saved file";
const NOT_HTML: &str = "view.not_html";

fn refusal(kind: &'static str, message: &str) -> LayoutRefusal {
    LayoutRefusal {
        kind,
        message: message.to_owned(),
    }
}

/// The HTML file a View shows, page or source, and in which form.
fn html_shown(display: &Display) -> Option<(String, HtmlForm)> {
    match display.kind {
        DisplayKind::Browser => crate::view_layout::file_of_page(display.url.as_deref()?)
            .map(|path| (path, HtmlForm::Page)),
        DisplayKind::File if hide_platform::path::is_html_file(&display.path) => {
            Some((display.path.clone(), HtmlForm::Source))
        }
        _ => None,
    }
}

impl Runtime {
    /// `view_show_as`. A refusal is the window's error to show, a change too.
    pub(super) fn view_show_as(&mut self, payload: ViewShowAsPayload) -> bool {
        let key = (payload.workspace.device_id, payload.workspace.path);
        let Some(place) = self.view_place(&key, &payload.display_id) else {
            self.set_error(
                LayoutError::UnknownDisplay(payload.display_id.clone()).kind(),
                "That View is gone",
                false,
            );
            return true;
        };
        let turned = match payload.form {
            HtmlForm::Page => self.turn_to_page(&key, &place, &payload.display_id, ""),
            HtmlForm::Source => self.turn_to_source(&key, &place, &payload.display_id),
        };
        if let Err(refused) = turned {
            self.set_error(refused.kind, refused.message, false);
        }
        self.persist_current_ui_state();
        true
    }

    /// The View at `place` of `key` that shows the HTML file `path`, page
    /// or source, from `origin` (Desk's desk names the checkout).
    pub(super) fn html_view_of(
        &self,
        key: &WorkspaceKey,
        place: &Place,
        origin: Option<&ViewOrigin>,
        path: &str,
    ) -> Option<(String, HtmlForm)> {
        self.view_layout_at(key, place)?
            .displays()
            .filter(|display| display.origin.as_ref() == origin)
            .find_map(|display| {
                html_shown(display)
                    .filter(|(shown, _)| shown == path)
                    .map(|(_, form)| (display.id.clone(), form))
            })
    }

    /// The HTML file `path` of a checkout opened as its page in the
    /// Workspace `key`: the View that shows its source there turns into its
    /// page, else the page opens as any page does (`place_browser`). The
    /// Workspace and the display it is in, or why it was refused.
    pub(super) fn open_file_page(
        &mut self,
        key: WorkspaceKey,
        path: &str,
        reveal: bool,
        opener: OpenedBy,
        origin: Option<ViewOrigin>,
    ) -> Result<(WorkspaceKey, String), LayoutRefusal> {
        if let Some(turned) = self.turn_source_to_page(&key, origin.as_ref(), path, "") {
            return turned.map(|id| (key, id));
        }
        let url = hide_platform::path::to_file_url(path, "");
        let workspace = ViewWorkspace {
            device_id: key.0,
            path: key.1,
        };
        self.place_browser(
            &url,
            Some(workspace),
            None,
            None,
            None,
            reveal,
            opener,
            origin,
        )
    }

    /// The View in front of `key` that shows the source of the HTML file
    /// `path` from `origin` turns into its page, at its `file:` address with
    /// `suffix` (a query or fragment): that View, or why it did not turn;
    /// `None` when no View there shows its source.
    pub(super) fn turn_source_to_page(
        &mut self,
        key: &WorkspaceKey,
        origin: Option<&ViewOrigin>,
        path: &str,
        suffix: &str,
    ) -> Option<Result<String, LayoutRefusal>> {
        let place = self.front_place(key);
        let Some((id, HtmlForm::Source)) = self.html_view_of(key, &place, origin, path) else {
            return None;
        };
        Some(self.turn_to_page(key, &place, &id, suffix).map(|()| id))
    }

    /// The View of `key` an agent's open of the HTML file `path` in `form`
    /// turns: the one showing it in the other form, the one at `place` first,
    /// else the one focused last, as an agent's open picks a View it reopens
    /// (`claim_existing_view`). Read only: it moves nothing.
    fn agent_html_view(
        &self,
        key: &WorkspaceKey,
        place: &Place,
        path: &str,
        form: HtmlForm,
    ) -> Option<String> {
        let other = |display: &&Display| {
            display.origin.is_none()
                && html_shown(display)
                    .is_some_and(|(shown, shown_as)| shown == path && shown_as != form)
        };
        self.view_layout_at(key, place)
            .and_then(|layout| {
                layout
                    .displays()
                    .filter(other)
                    .max_by_key(|d| d.last_focused_unix_ms)
                    .map(|d| d.id.clone())
            })
            .or_else(|| {
                self.view_displays(key)
                    .filter(other)
                    .max_by_key(|d| d.last_focused_unix_ms)
                    .map(|d| d.id.clone())
            })
    }

    /// An agent's open of the HTML file `path` as its page: the View that
    /// shows its source turns into its page where it stands, brought to
    /// `place` as the agent's open brings any View it reopens, with the
    /// `file:` address's `suffix`. A source with unsaved work refuses before
    /// anything moves. The View, or `None` when no View shows its source.
    pub(super) fn agent_turn_to_page(
        &mut self,
        key: &WorkspaceKey,
        place: &Place,
        path: &str,
        suffix: &str,
    ) -> Result<Option<String>, LayoutRefusal> {
        let Some(id) = self.agent_html_view(key, place, path, HtmlForm::Page) else {
            return Ok(None);
        };
        let kept = self
            .view_displays(key)
            .find(|display| display.id == id)
            .and_then(|display| display.tab_id.as_deref())
            .is_some_and(|tab| self.document_kept(tab));
        if kept {
            return Err(refusal(UNSAVED_SOURCE, UNSAVED_MESSAGE));
        }
        let Some((id, at)) = self.claim_existing_view(key, place, |display| display.id == id)
        else {
            return Ok(None);
        };
        self.turn_to_page(key, &at, &id, suffix)?;
        Ok(Some(id))
    }

    /// An agent's open of the HTML file `path` as its source: the View that
    /// shows its page, brought to `place` as the agent's open brings any View
    /// it reopens, for the read document to replace in place. The View and
    /// where it stands, or `None` when no View shows its page.
    pub(super) fn agent_page_to_turn(
        &mut self,
        key: &WorkspaceKey,
        place: &Place,
        path: &str,
    ) -> Option<(String, Place)> {
        let id = self.agent_html_view(key, place, path, HtmlForm::Source)?;
        self.claim_existing_view(key, place, |display| display.id == id)
    }

    /// The source View `id` of an HTML file turns into its page in place,
    /// and its document leaves the editor when no other View shows it. A
    /// source with unsaved work stays: the page would show the saved file.
    fn turn_to_page(
        &mut self,
        key: &WorkspaceKey,
        place: &Place,
        id: &str,
        suffix: &str,
    ) -> Result<(), LayoutRefusal> {
        let display = self
            .view_layout_at(key, place)
            .and_then(|layout| layout.display(id))
            .ok_or_else(|| LayoutRefusal::from(LayoutError::UnknownDisplay(id.to_owned())))?;
        let (path, form) = html_shown(display)
            .ok_or_else(|| refusal(NOT_HTML, "That View is not an HTML file"))?;
        if form == HtmlForm::Page {
            return Ok(());
        }
        let tab = display.tab_id.clone();
        if tab.as_deref().is_some_and(|tab| self.document_kept(tab)) {
            return Err(refusal(UNSAVED_SOURCE, UNSAVED_MESSAGE));
        }
        let url = hide_platform::path::to_file_url(&path, suffix);
        let load = self.next_browser_load();
        self.change_view_layout(key, place, |layout, stamp| {
            let display = layout
                .display_mut(id)
                .ok_or_else(|| LayoutError::UnknownDisplay(id.to_owned()))?;
            display.kind = DisplayKind::Browser;
            display.path.clear();
            display.tab_id = None;
            display.committed = None;
            display.preview = false;
            display.url = Some(url);
            display.title = None;
            display.load = load;
            layout.focus(id, stamp)?;
            Ok(((), true))
        })?;
        if let Some(tab) = tab {
            self.retire_unshown_document(key, &tab);
        }
        Ok(())
    }

    /// The page View `id` of a checkout's HTML file turns into its source in
    /// place once the file is read (`show_file_in_view` with `replace`).
    fn turn_to_source(
        &mut self,
        key: &WorkspaceKey,
        place: &Place,
        id: &str,
    ) -> Result<(), LayoutRefusal> {
        let display = self
            .view_layout_at(key, place)
            .and_then(|layout| layout.display(id))
            .ok_or_else(|| LayoutRefusal::from(LayoutError::UnknownDisplay(id.to_owned())))?;
        let (path, form) = html_shown(display)
            .ok_or_else(|| refusal(NOT_HTML, "That View is not an HTML file"))?;
        if form == HtmlForm::Source {
            return Ok(());
        }
        let checkout = match &display.origin {
            Some(origin) => self.checkout_ids(&origin.device_id, &origin.path),
            None => self.display_source(key, &path),
        }
        .ok_or_else(|| {
            refusal(
                "file.invalid_context",
                "The page's file is in no checkout Hide shows",
            )
        })?;
        let prepared = self
            .prepare_file_tab(&checkout.0, &checkout.1, &path)
            .map_err(|message| refusal("file.open_failed", &message))?;
        self.show_file_in_view(
            prepared,
            key,
            &checkout.0,
            &checkout.1,
            &path,
            false,
            false,
            Some(id),
        );
        Ok(())
    }

    /// The editor tab `tab` leaves when no View shows it any more, as a
    /// replaced preview's does.
    fn retire_unshown_document(&mut self, key: &WorkspaceKey, tab: &str) {
        let shown = self
            .view_displays(key)
            .any(|display| display.tab_id.as_deref() == Some(tab));
        if shown || self.desk_holds_tab(tab) {
            return;
        }
        if let Some(index) = self
            .snapshot
            .editor
            .tabs
            .iter()
            .position(|held| held.id == tab)
        {
            self.retire_editor_tab(index);
            self.rebuild_tab_strips();
        }
    }
}
