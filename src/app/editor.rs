use super::*;
use crate::image::{decode, Photo};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Target {
    #[default]
    Post,
    Avatar,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    Append,
    Remove,
    Jump(usize),
    Save,
    Discard,
    Resume(usize),
    Forget(usize),
    Submit,
    SubmitAnyway,
    OpenCamera(Target),
    Capture,
    Flip,
    Import(Target, u8),
    AddAlt(usize),
    SaveAlt,
    RemovePhoto(usize),
    Label(u8),
    RemoveQuote,
    Profile,
    CancelShare,
}
#[derive(Default)]
pub struct Editor {
    pub draft: Draft,
    pub at: usize,
    pub alt: Option<usize>,
    pub thumbs: Vec<Photo>,
    pub avatar: Option<Attachment>,
    pub avatar_thumb: Option<Photo>,
    pub live: Option<Photo>,
    pub flip: bool,
    pub camera_error: Option<&'static str>,
    pub target: Target,
    pub completed: usize,
}
impl Editor {
    pub fn part(&self) -> Option<&Part> {
        self.draft.parts.get(self.at)
    }
}
impl App {
    pub(super) fn compose(&mut self, reply: Option<LinkToPost>, quote: Option<LinkToPost>) {
        let Ok(mut draft) = Draft::new() else {
            self.notify("Can’t start a post right now.");
            return;
        };
        draft.reply = reply;
        draft.parts[0].quote = quote;
        self.open_editor(draft)
    }
    fn open_editor(&mut self, draft: Draft) {
        if draft.parts.is_empty() {
            return;
        }
        self.push(Page::Compose);
        self.editor = Editor {
            draft,
            ..Default::default()
        };
        self.jump(0)
    }
    fn jump(&mut self, i: usize) {
        if i >= self.editor.draft.parts.len() {
            return;
        }
        self.editor.at = i;
        self.alt.clear();
        self.editor.alt = None;
        self.suggestions.clear();
        let part = &self.editor.draft.parts[i];
        self.input = part.text.clone();
        self.editor.thumbs = part
            .photos
            .iter()
            .map(|p| p.preview().unwrap_or_default())
            .collect();
        self.field = Some(Field::Post);
    }
    pub(super) fn sync_part(&mut self) {
        if let Some(part) = self.editor.draft.parts.get_mut(self.editor.at) {
            part.text = self.input.clone();
            if let Some(i) = self.editor.alt {
                if let Some(photo) = part.photos.get_mut(i) {
                    photo.alt = self.alt.clone()
                }
            }
        }
    }
    fn store_drafts(&mut self) {
        if !self.preview && self.mode != Mode::Memory {
            self.draft_seq = self.issue(Job::SaveDrafts(
                self.user.profile.did.clone(),
                self.drafts.clone(),
            ))
        }
    }
    pub(super) fn remember_draft(&mut self, close: bool) -> bool {
        self.sync_part();
        let draft = &self.editor.draft;
        if draft.empty() {
            return false;
        }
        let others = self.drafts.iter().filter(|d| d.id != draft.id);
        if others.clone().count() >= compose::MAX_DRAFTS
            || others.map(Draft::bytes).sum::<usize>() + draft.bytes() > 7_500_000
        {
            self.notify("Drafts are full. Remove an older draft first.");
            return false;
        }
        self.drafts.retain(|d| d.id != draft.id);
        self.drafts.insert(0, draft.clone());
        self.store_drafts();
        if close {
            self.exit_editor();
            self.notify(if self.mode == Mode::Memory || self.preview {
                "Draft saved until you close VioletSky"
            } else {
                "Draft saved"
            })
        }
        true
    }
    fn exit_editor(&mut self) {
        self.editor = Editor::default();
        self.input.zeroize();
        self.alt.zeroize();
        self.sheet = None;
        if self.view().page == Page::Compose {
            self.back()
        }
    }
    fn forget_current(&mut self) {
        let count = self.drafts.len();
        self.drafts.retain(|d| d.id != self.editor.draft.id);
        if self.drafts.len() != count {
            self.store_drafts()
        }
    }
    fn submit_part(&mut self) {
        let draft = &self.editor.draft;
        let Some(part) = draft.parts.first().cloned() else {
            return;
        };
        let reply = draft.reply.as_ref().map(|r| (r.root.clone(), r.id.clone()));
        self.field = None;
        self.suggestions.clear();
        self.suggest_request = 0;
        self.change(
            Pending::Publish,
            Change::Publish {
                part: Box::new(part),
                reply,
            },
        )
    }
    pub(super) fn published(&mut self, id: Subject) {
        self.user.profile.posts = self.user.profile.posts.saturating_add(1);
        if self.editor.draft.parts.is_empty() {
            return;
        }
        let sent = self.editor.draft.parts.remove(0);
        self.editor.completed += 1;
        if self.editor.draft.parts.is_empty() {
            let thread = self.editor.completed > 1;
            self.forget_current();
            self.exit_editor();
            if self.view().page == Page::Drafts {
                self.back()
            }
            self.notify(if thread { "Thread posted" } else { "Post sent" });
            self.load(false)
        } else {
            let root = self
                .editor
                .draft
                .reply
                .as_ref()
                .map(|r| r.root.clone())
                .unwrap_or_else(|| id.clone());
            self.editor.draft.reply = Some(LinkToPost {
                id,
                root,
                author: self.user.profile.clone(),
                body: sent.text,
            });
            self.jump(0);
            self.remember_draft(false);
            self.submit_part()
        }
    }
    fn attach(&mut self, photo: &Photo, target: Target) -> Result<()> {
        let attachment = Attachment::photo(
            photo,
            if target == Target::Avatar {
                800_000
            } else {
                1_000_000
            },
        )?;
        let thumb = attachment.preview()?;
        match target {
            Target::Avatar => {
                self.editor.avatar = Some(attachment);
                self.editor.avatar_thumb = Some(thumb)
            }
            Target::Post => {
                if attachment.jpg.len() + self.editor.draft.bytes() > 7_500_000 {
                    return Err(Error("This draft has too many photos."));
                }
                let part = self
                    .editor
                    .draft
                    .parts
                    .get_mut(self.editor.at)
                    .ok_or(crate::http::INVALID)?;
                if part.photos.len() >= compose::MAX_PHOTOS {
                    return Err(Error("Up to four photos per post."));
                }
                part.photos.push(attachment);
                self.editor.thumbs.push(thumb)
            }
        }
        Ok(())
    }
    fn import(&mut self, target: Target, n: u8) -> Result<()> {
        if !(1..=4).contains(&n) {
            return Err(crate::http::INVALID);
        }
        let path = std::path::PathBuf::from(format!("/data/violetsky.image{n}"));
        let bytes = crate::store::read(&path, 8 << 20)?
            .ok_or(Error("Send a photo to this slot with Violet Agent."))?;
        let photo = decode(&bytes, if target == Target::Avatar { 700 } else { 1600 })
            .map_err(|_| Error("Can’t open this image."))?;
        self.attach(&photo, target)
    }
    pub(super) fn edit_action(&mut self, action: Edit) {
        use Edit::*;
        if self.pending(&Pending::Publish) || self.pending(&Pending::Profile) {
            return;
        }
        self.sheet = None;
        let i = self.editor.at;
        match action {
            Resume(n) => {
                if let Some(draft) = self.drafts.get(n) {
                    self.open_editor(draft.clone())
                }
            }
            Forget(n) => {
                if n < self.drafts.len() {
                    self.drafts.remove(n);
                    self.store_drafts()
                }
            }
            Save => {
                if !self.remember_draft(true) && self.editor.draft.empty() {
                    self.exit_editor()
                }
            }
            Discard => {
                self.forget_current();
                self.exit_editor()
            }
            Jump(j) => {
                self.sync_part();
                self.jump(j)
            }
            Append => {
                self.sync_part();
                if self.editor.draft.parts.len() >= compose::MAX_PARTS {
                    self.notify("Up to 12 posts per thread.");
                    return;
                }
                if let Some(p) = self.editor.part() {
                    if let Err(e) = p.validate() {
                        self.notify(e.0);
                        return;
                    }
                }
                if let Ok(part) = Part::new() {
                    self.editor.draft.parts.push(part);
                    self.jump(self.editor.draft.parts.len() - 1)
                }
            }
            Remove if self.editor.draft.parts.len() > 1 => {
                self.editor.draft.parts.remove(i);
                self.jump(i.saturating_sub(1))
            }
            Submit | SubmitAnyway => {
                self.sync_part();
                if let Err(e) = self.editor.draft.validate() {
                    self.notify(e.0);
                    return;
                }
                if action == Submit
                    && self
                        .editor
                        .draft
                        .parts
                        .iter()
                        .any(|p| p.photos.iter().any(|ph| ph.alt.trim().is_empty()))
                {
                    self.confirm("Post without full alt text", Action::Edit(SubmitAnyway));
                    return;
                }
                if self.preview {
                    self.notify(SIGN_IN.0);
                    return;
                }
                self.remember_draft(false);
                self.submit_part()
            }
            OpenCamera(target) => {
                self.editor.target = target;
                self.editor.camera_error = None;
                self.push(Page::Camera)
            }
            Flip => {
                self.editor.flip = self.editor.camera_error.is_none();
                self.editor.live = None;
                self.editor.camera_error = None
            }
            Capture => {
                if let Some(frame) = self.editor.live.take() {
                    let target = self.editor.target;
                    self.back();
                    if let Err(e) = self.attach(&frame, target) {
                        self.notify(e.0)
                    }
                }
            }
            Import(target, n) => {
                if let Err(e) = self.import(target, n) {
                    self.notify(e.0)
                }
            }
            AddAlt(j) => {
                if let Some(p) = self.editor.part().and_then(|p| p.photos.get(j)) {
                    self.alt = p.alt.clone();
                    self.editor.alt = Some(j);
                    self.field = Some(Field::Alt)
                }
            }
            SaveAlt => {
                self.sync_part();
                self.editor.alt = None;
                self.alt.zeroize();
                self.field = None
            }
            RemovePhoto(j) => {
                if let Some(p) = self.editor.draft.parts.get_mut(i) {
                    if j < p.photos.len() {
                        p.photos.remove(j);
                        self.editor.thumbs.remove(j);
                    }
                    self.editor.alt = None;
                    self.alt.clear();
                    self.field = None
                }
            }
            RemoveQuote => {
                if let Some(p) = self.editor.draft.parts.get_mut(i) {
                    p.quote = None
                }
            }
            Label(k) => {
                if let Some(p) = self.editor.draft.parts.get_mut(i) {
                    p.warning = match k {
                        1 => "nudity",
                        2 => "sexual",
                        3 => "graphic-media",
                        4 => "porn",
                        _ => "",
                    }
                    .into()
                }
            }
            Profile => {
                self.field = None;
                self.change(
                    Pending::Profile,
                    Change::Profile {
                        display: self.name.trim().into(),
                        bio: self.bio.clone(),
                        avatar: self.editor.avatar.clone(),
                    },
                )
            }
            CancelShare => self.share = None,
            _ => (),
        }
    }
}
