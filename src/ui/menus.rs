use super::*;
use crate::api::ChatAction;

type Entry<'a> = (&'a str, &'a str, A);
fn confirm(label: &str, action: A) -> A {
    A::sheet(Sheet::Confirm(label.into(), Box::new(action)))
}
impl Ui {
    pub(super) fn menu_entries<'a>(&self, a: &'a App, s: &'a Sheet) -> Vec<Entry<'a>> {
        let mut list: Vec<Entry> = vec![];
        match s {
            Sheet::Post(i) | Sheet::Share(i) | Sheet::Repost(i) => {
                let Some(Item::Post(post)) = a.view().content.rows.get(*i) else {
                    return vec![];
                };
                let act = |op| A::Row(*i, op);
                if matches!(s, Sheet::Repost(_)) {
                    list.push((
                        "repeat-2",
                        if post.reposted.is_empty() {
                            "Repost"
                        } else {
                            "Undo repost"
                        },
                        act(Op::ConfirmRepost),
                    ));
                    if !post.quote_disabled {
                        list.push(("quote", "Quote post", act(Op::Quote)))
                    }
                } else if matches!(s, Sheet::Share(_)) {
                    list.push(("send", "Send in a message", act(Op::Send)));
                    list.push((
                        "qr-code",
                        "Share link",
                        A::sheet(Sheet::Link(post.id.link())),
                    ));
                } else {
                    if !post.reply_disabled {
                        list.push(("message-circle", "Reply", act(Op::Reply)))
                    }
                    list.push((
                        "bookmark",
                        if post.saved {
                            "Remove bookmark"
                        } else {
                            "Bookmark"
                        },
                        act(Op::Save),
                    ));
                    list.push(("share", "Share", act(Op::Share)));
                    list.push((
                        "bell-off",
                        if post.thread_muted {
                            "Unmute thread"
                        } else {
                            "Mute thread"
                        },
                        act(Op::Thread),
                    ));
                    if post.author.did == a.user.profile.did {
                        list.push((
                            "trash-2",
                            "Delete post",
                            confirm("Delete this post permanently", act(Op::Delete)),
                        ))
                    } else {
                        list.push(("eye-off", "Hide post here", act(Op::Hide)));
                        list.push((
                            "bell-off",
                            "Mute account",
                            confirm("Mute this account", act(Op::Mute)),
                        ));
                        list.push((
                            "shield",
                            "Block account",
                            confirm("Block this account", act(Op::Block)),
                        ));
                        list.push(("flag", "Report post", act(Op::Report)));
                    }
                }
            }
            Sheet::Profile => {
                if let Some(profile) = &a.view().content.profile {
                    list.push(("share", "Share profile", A::Profile(Op::Share)));
                    list.push(("list", "Lists", A::Open(Stream::Lists(profile.did.clone()))));
                    if profile.did != a.user.profile.did {
                        let label = if profile.muted {
                            "Unmute account"
                        } else {
                            "Mute account"
                        };
                        list.push(("bell-off", label, A::Profile(Op::Mute)));
                        let label = if profile.blocking.is_empty() {
                            "Block account"
                        } else {
                            "Unblock account"
                        };
                        list.push(("shield", label, confirm(label, A::Profile(Op::Block))));
                        list.push(("flag", "Report account", A::Profile(Op::Report)));
                    } else if !a.preview {
                        list.push(("pen-line", "Edit profile", A::Profile(Op::Follow)))
                    }
                }
            }
            Sheet::SignOut => list.push(("log-out", "Sign out and clear local drafts", A::SignOut)),
            Sheet::Confirm(label, action) => list.push(("check", label, (**action).clone())),
            Sheet::Composer => {
                list.push(("file-text", "Save draft", A::Edit(Edit::Save)));
                if a.editor.draft.parts.len() > 1 {
                    list.push((
                        "trash-2",
                        "Remove this post",
                        confirm("Remove this part of the thread", A::Edit(Edit::Remove)),
                    ))
                }
            }
            Sheet::Discard => {
                list.push(("file-text", "Save draft", A::Edit(Edit::Save)));
                list.push(("trash-2", "Discard draft", A::Edit(Edit::Discard)));
            }
            Sheet::Image => {
                let target = if a.view().page == Page::ProfileEdit {
                    Target::Avatar
                } else {
                    Target::Post
                };
                list.push(("camera", "Take a photo", A::Edit(Edit::OpenCamera(target))));
                for (i, label) in [
                    "Agent photo 1",
                    "Agent photo 2",
                    "Agent photo 3",
                    "Agent photo 4",
                ]
                .iter()
                .enumerate()
                {
                    list.push(("image", label, A::Edit(Edit::Import(target, i as u8 + 1))))
                }
            }
            Sheet::Warning => {
                let selected = a
                    .editor
                    .part()
                    .map(|p| p.warning.as_str())
                    .unwrap_or_default();
                for (i, (slug, title)) in [
                    ("", "No content warning"),
                    ("nudity", "Nudity"),
                    ("sexual", "Suggestive"),
                    ("graphic-media", "Graphic media"),
                    ("porn", "Adult content"),
                ]
                .into_iter()
                .enumerate()
                {
                    list.push((
                        if selected == slug { "check" } else { "shield" },
                        title,
                        A::Edit(Edit::Label(i as u8)),
                    ))
                }
            }
            Sheet::Conversation => {
                if let Some(c) = &a.channel {
                    list.push(("user", "View profile", A::Go(c.peer.did.clone())));
                    if c.request {
                        list.push(("check", "Accept chat", A::Chat(ChatAction::Accept)))
                    }
                    if c.unread != 0 {
                        list.push(("check-check", "Mark as read", A::Chat(ChatAction::Read)))
                    }
                    if c.muted {
                        list.push(("bell", "Unmute conversation", A::Chat(ChatAction::Unmute)))
                    } else {
                        list.push(("bell-off", "Mute conversation", A::Chat(ChatAction::Mute)))
                    }
                    list.push((
                        "log-out",
                        "Leave conversation",
                        confirm("Leave this conversation", A::Chat(ChatAction::Leave)),
                    ));
                }
            }
            Sheet::Message(i) => {
                if let Some(Item::Message(msg)) = a.view().content.rows.get(*i) {
                    if !msg.quote.is_empty() {
                        list.push(("quote", "Open shared post", A::Go(msg.quote.clone())))
                    }
                    if !msg.deleted {
                        list.push((
                            "trash-2",
                            "Delete for me",
                            confirm("Delete this message for me", A::DeleteMessage(*i)),
                        ))
                    }
                }
            }
            Sheet::ChatAccess => list.push((
                "message-circle",
                if a.user.chat {
                    "Turn off direct messages"
                } else if a.user.chat_granted {
                    "Turn on direct messages"
                } else {
                    "Sign in with message access"
                },
                A::EnableChat,
            )),
            _ => (),
        }
        list
    }
    pub(super) fn report(&mut self, a: &App) {
        self.title("Report");
        let p = self.p;
        if a.field.is_none() {
            self.d.label(41, 248, "What’s wrong?", Strong, 38, p.fg);
            for (i, (label, _)) in crate::api::REASONS.iter().enumerate() {
                let y = 365 + 93 * i as i32;
                self.d.label(43, y, label, Sans, 31, p.fg);
                self.d.outline(R::mid(648, y, 38, 38), 19, 3, p.muted);
                if a.report_kind as usize == i {
                    self.d.circle(648, y, 13, p.accent)
                }
                self.d.hit(R(21, y - 44, 672, 88), A::FileReport(i as u8))
            }
        }
        let y = if a.field.is_some() { 220 } else { 918 };
        self.input(a, Field::Reason, y, "Add details (optional)");
        self.lines(
            43,
            y + 139,
            620,
            "Your report goes to Bluesky’s moderation team. They can see which account sent it.",
            27,
            p.dim,
            4,
        );
        if a.pending(&Pending::Report) {
            self.loading(360, y + 371)
        } else {
            self.button(
                R(42, y + 318, 636, 98),
                "Send report",
                true,
                A::SubmitReport,
            )
        }
    }
}
