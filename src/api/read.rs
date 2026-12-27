use super::*;
impl Api<'_> {
    pub fn page(
        &mut self,
        stream: &Stream,
        cursor: &str,
        policy: &Policy,
        local: &[String],
    ) -> Result<Chunk> {
        use Stream::*;
        if !cursor.is_empty() && !stream.pageable() {
            return Err(INVALID);
        }
        // A shared link may address a record by handle. Resolve it through
        // the configured service before sending a record URI to AppView.
        let resolved;
        let stream = match stream {
            Thread(uri) | List(uri) | Starter(uri) | Home(uri)
                if uri.starts_with("at://") && !uri.starts_with("at://did:") =>
            {
                let (actor, path) = uri[5..].split_once('/').ok_or(INVALID)?;
                let name = crate::auth::handle(actor)?;
                let owner = self.profile(&name)?;
                let did = owner.did;
                if !did.starts_with("did:") || did.contains('/') {
                    return Err(INVALID);
                }
                let canonical = format!("at://{did}/{path}");
                resolved = match stream {
                    Thread(_) => Thread(canonical),
                    List(_) => List(canonical),
                    Starter(_) => Starter(canonical),
                    _ => Home(canonical),
                };
                &resolved
            }
            _ => stream,
        };
        let limit = PAGE.to_string();
        let mut args = vec![("limit", limit.as_str())];
        if !cursor.is_empty() {
            args.push(("cursor", cursor))
        }
        let mut profile = None;
        let endpoint = match stream {
            Home(uri) if uri == "following" => {
                self.did()?;
                "app.bsky.feed.getTimeline"
            }
            Home(uri) if uri.contains("/app.bsky.graph.list/") => {
                args.push(("list", uri));
                "app.bsky.feed.getListFeed"
            }
            Home(uri) => {
                args.push(("feed", uri));
                "app.bsky.feed.getFeed"
            }
            Author(user, tab) => {
                if cursor.is_empty() {
                    let person = self.profile(user)?;
                    if person.hidden() || policy.labels(&person.labels) == Visibility::Hide {
                        return Ok(Chunk {
                            profile: Some(person),
                            rows: vec![Item::Notice("Posts unavailable".into())],
                            ..Chunk::default()
                        });
                    }
                    profile = Some(person)
                }
                args.push(("actor", user));
                match tab {
                    3 => "app.bsky.feed.getActorFeeds",
                    4 => "app.bsky.graph.getActorStarterPacks",
                    5 => "app.bsky.feed.getActorLikes",
                    _ => {
                        args.push((
                            "filter",
                            match tab {
                                1 => "posts_and_replies_only",
                                2 => "posts_with_media",
                                _ => "posts_no_replies",
                            },
                        ));
                        if *tab == 0 {
                            args.push(("includePins", "true"))
                        }
                        "app.bsky.feed.getAuthorFeed"
                    }
                }
            }
            Thread(uri) => {
                args = vec![("uri", uri), ("depth", "2"), ("parentHeight", "5")];
                "app.bsky.feed.getPostThread"
            }
            Search(q, tab) => {
                args.push(("q", q));
                match tab {
                    2 => "app.bsky.actor.searchActors",
                    3 => {
                        args.pop();
                        args.push(("query", q));
                        "app.bsky.unspecced.getPopularFeedGenerators"
                    }
                    _ => {
                        args.push(("sort", if *tab == 0 { "top" } else { "latest" }));
                        "app.bsky.feed.searchPosts"
                    }
                }
            }
            Explore => "app.bsky.unspecced.getTrendingTopics",
            Alerts(tab) => {
                self.did()?;
                if *tab == 1 {
                    args.push(("reasons", "mention"))
                }
                if *tab == 2 {
                    args.extend([("reasons", "reply"), ("reasons", "quote")])
                }
                "app.bsky.notification.listNotifications"
            }
            Inbox(requests) => {
                args.push(("status", if *requests { "request" } else { "accepted" }));
                "chat.bsky.convo.listConvos"
            }
            Messages(id) => {
                args.push(("convoId", id));
                "chat.bsky.convo.getMessages"
            }
            Saved => {
                self.did()?;
                "app.bsky.bookmark.getBookmarks"
            }
            Feeds(user) => {
                args.push(("actor", user));
                "app.bsky.feed.getActorFeeds"
            }
            List(uri) => {
                args.push(("list", uri));
                "app.bsky.graph.getList"
            }
            Starter(uri) => {
                args = vec![("starterPack", uri)];
                "app.bsky.graph.getStarterPack"
            }
            Lists(user) => {
                args.push(("actor", user));
                "app.bsky.graph.getLists"
            }
            Packs(user) => {
                args.push(("actor", user));
                "app.bsky.graph.getActorStarterPacks"
            }
            Followers(user) => {
                args.push(("actor", user));
                "app.bsky.graph.getFollowers"
            }
            Following(user) => {
                args.push(("actor", user));
                "app.bsky.graph.getFollows"
            }
            Likes(uri) => {
                args.push(("uri", uri));
                "app.bsky.feed.getLikes"
            }
            Reposted(uri) => {
                args.push(("uri", uri));
                "app.bsky.feed.getRepostedBy"
            }
            Quotes(uri) => {
                args.push(("uri", uri));
                "app.bsky.feed.getQuotes"
            }
            Blocks => {
                self.did()?;
                "app.bsky.graph.getBlocks"
            }
            Mutes => {
                self.did()?;
                "app.bsky.graph.getMutes"
            }
            Picks => "app.bsky.unspecced.getPopularFeedGenerators",
        };
        let res = self.get(endpoint, &args)?;
        let mut page = parse::chunk(stream, &res, self.did().unwrap_or(""), policy, local)?;
        if matches!(stream, Alerts(_)) {
            self.previews(&mut page, policy, local)
        }
        page.profile = profile;
        Ok(page)
    }
    fn previews(&mut self, page: &mut Chunk, policy: &Policy, local: &[String]) {
        let args = page
            .rows
            .iter()
            .filter_map(|row| match row {
                Item::Alert(a) if a.subject.contains("/app.bsky.feed.post/") => {
                    Some(("uris", a.subject.as_str()))
                }
                _ => None,
            })
            .take(20)
            .collect::<Vec<_>>();
        if args.is_empty() {
            return;
        }
        if let Ok(response) = self.get("app.bsky.feed.getPosts", &args) {
            for p in arr(&response["posts"]).iter().filter_map(Post::parse) {
                for row in &mut page.rows {
                    if let Item::Alert(a) = row {
                        if p.id.uri == a.subject && policy.evaluate(&p, local) == Visibility::Show {
                            a.preview = p.body.clone()
                        }
                    }
                }
            }
        }
    }
}
