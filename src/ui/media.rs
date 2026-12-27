use super::*;
impl Ui {
    pub(super) fn media(&mut self, a: &App, p: &Post, x: i32, y: i32, w: i32) -> i32 {
        let n = p.images.len();
        let one = &p.images[0];
        let h = if n > 1 {
            w * 2 / 3
        } else if one.width > 0 && one.height > 0 {
            (one.height as i64 * w as i64 / one.width as i64).clamp(
                w as i64 / 2,
                if p.video.is_empty() {
                    w as i64 * 5 / 4
                } else {
                    w as i64 * 3 / 2
                },
            ) as i32
        } else {
            w * 9 / 16
        };
        if y + h <= self.d.clip.1 || y >= self.d.clip.bottom() {
            return y + h;
        }
        if !p.video.is_empty() {
            self.video_card(a, p, R(x, y, w, h), 22, &p.id.uri);
            return y + h;
        }
        for (i, photo) in p.images.iter().take(4).enumerate() {
            let left = w / 2 - 2;
            let hh = h / 2 - 2;
            let r = match n {
                1 => R(x, y, w, h),
                2 => R(x + i as i32 * (left + 4), y, left, h),
                3 if i == 0 => R(x, y, left, h),
                3 => R(x + left + 4, y + (i as i32 - 1) * (hh + 4), left, hh),
                _ => R(
                    x + (i as i32 % 2) * (left + 4),
                    y + (i as i32 / 2) * (hh + 4),
                    left,
                    hh,
                ),
            };
            self.d.round(r, 22, self.p.surface);
            if let Some(im) = self.images.get(
                &photo.thumb,
                if a.settings().data_saver || n > 1 {
                    300
                } else {
                    600
                },
            ) {
                self.cover(&im, r, 22)
            } else {
                self.icon("image", r.cx(), r.cy(), 44, self.p.muted)
            }
            self.d.hit(r, A::sheet(Sheet::Photo(p.images.clone(), i)));
            if !photo.alt.is_empty() {
                let pill = R(r.0 + 12, r.bottom() - 50, 70, 39);
                self.d.round(pill, 12, 0xc8151519);
                self.d
                    .center(pill.cx(), pill.cy(), "ALT", Strong, 21, WHITE);
                self.d.hit(
                    R(pill.0 - 10, pill.1 - 15, 105, 68),
                    A::Push(Page::Description(
                        "Image description".into(),
                        photo.alt.clone(),
                    )),
                )
            }
        }
        y + h
    }
    pub(super) fn quote(
        &mut self,
        a: &App,
        parent: &Post,
        q: &Post,
        x: i32,
        y: i32,
        w: i32,
    ) -> i32 {
        let at = self.d.hits.len();
        self.portrait(&q.author, x + 43, y + 44, 24);
        let n = self.fit(
            x + 79,
            y + 44,
            &q.author.name,
            Strong,
            26,
            w - 136,
            self.p.fg,
        );
        if n < w - 215 {
            self.fit(
                x + 92 + n,
                y + 44,
                &format!("@{}", q.author.handle),
                Sans,
                23,
                w - 119 - n,
                self.p.muted,
            );
        }
        let mut end = self.lines(x + 20, y + 84, w - 40, &q.body, 27, self.p.fg, 6);
        if !q.video.is_empty() {
            let rect = R(x + 16, end + 16, w - 32, (w - 32) * 9 / 16);
            self.video_card(a, q, rect, 14, &parent.id.uri);
            end = rect.bottom()
        } else if let Some(im) = q.images.first() {
            if end + 225 > self.d.clip.1 && end < self.d.clip.bottom() {
                let r = R(x + 16, end + 16, w - 32, 205);
                self.d.round(r, 14, self.p.surface);
                if let Some(image) = self.images.get(&im.thumb, 300) {
                    self.cover(&image, r, 14)
                }
            }
            end += 221;
        }
        end += 22;
        let rect = R(x, y, w, end - y);
        self.d.outline(rect, 26, 2, self.p.line);
        self.d
            .hits
            .insert(at, (rect.intersect(self.d.clip), A::Go(q.id.uri.clone())));
        end
    }
    pub(super) fn link_card(&mut self, c: &Card, x: i32, y: i32, w: i32) -> i32 {
        let mut at = y;
        if !c.image.is_empty() {
            let rect = R(x, y, w, w / 2);
            if rect.bottom() > self.d.clip.1 && y < self.d.clip.bottom() {
                self.d.round(rect, 19, self.p.surface);
                if let Some(im) = self.images.get(&c.image, 600) {
                    self.cover(&im, rect, 19)
                }
            }
            at += w / 2;
        }
        self.fit(x + 21, at + 41, &c.title, Strong, 27, w - 42, self.p.fg);
        let hostname = url::Url::parse(&c.uri)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        self.fit(
            x + 21,
            at + 84,
            if c.detail.is_empty() {
                &hostname
            } else {
                &c.detail
            },
            Sans,
            24,
            w - 42,
            self.p.dim,
        );
        let r = R(x, y, w, at - y + 119);
        self.d.outline(r, 22, 2, self.p.line);
        self.d.hit(r, A::Go(c.uri.clone()));
        r.bottom()
    }
}
