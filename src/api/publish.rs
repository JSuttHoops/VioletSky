use super::*;
use crate::compose::{facets, Attachment, Part};
use serde_json::json;

impl Api<'_> {
    pub(super) fn upload(&mut self, photo: &Attachment) -> Result<Value> {
        let bytes = photo.bytes()?;
        let mut response = self.call(
            "com.atproto.repo.uploadBlob",
            &[],
            Some(("image/jpeg", &bytes)),
        )?;
        let blob = response["blob"].take();
        if blob["$type"] != "blob"
            || blob["mimeType"] != "image/jpeg"
            || s(&blob["ref"]["$link"]).is_empty()
        {
            return Err(INVALID);
        }
        Ok(blob)
    }
    pub(super) fn publish(
        &mut self,
        part: Part,
        reply: Option<(Subject, Subject)>,
    ) -> Result<Subject> {
        part.validate()?;
        let spans = facets(&part.text, |handle| {
            let v = self
                .get("com.atproto.identity.resolveHandle", &[("handle", handle)])
                .ok()?;
            field(&v, "did")
                .ok()
                .filter(|did| did.starts_with("did:"))
                .map(str::to_owned)
        });
        let mut record = json!({"text":part.text,"facets":spans});
        if let Some((root, parent)) = reply {
            if !root.valid() || !parent.valid() {
                return Err(INVALID);
            }
            record["reply"] = json!({"root":root.json(),"parent":parent.json()})
        }
        if !part.warning.is_empty() {
            record["labels"] = json!({"$type":"com.atproto.label.defs#selfLabels","values":[{"val":part.warning}]});
        }
        let quote = if let Some(quote) = part.quote {
            if !quote.id.valid() {
                return Err(INVALID);
            }
            Some(json!({"$type":"app.bsky.embed.record","record":quote.id.json()}))
        } else {
            None
        };
        let mut images = Vec::new();
        for photo in &part.photos {
            let blob = self.upload(photo)?;
            images.push(json!({"image":blob,"alt":photo.alt,"aspectRatio":{"width":photo.width,"height":photo.height}}));
        }
        if !images.is_empty() {
            let media = json!({"$type":"app.bsky.embed.images","images":images});
            record["embed"] = if let Some(record) = quote {
                json!({"$type":"app.bsky.embed.recordWithMedia","record":record,"media":media})
            } else {
                media
            };
        } else if let Some(q) = quote {
            record["embed"] = q
        }
        // A stable key per part prevents duplicate posts after a lost response.
        let result = self.create_record(POST, record.clone(), Some(&part.key));
        if result.is_err() {
            let owner = self.did()?.to_owned();
            if let Ok(existing) = self.get(
                "com.atproto.repo.getRecord",
                &[("repo", &owner), ("collection", POST), ("rkey", &part.key)],
            ) {
                let expected = format!("at://{owner}/{POST}/{}", part.key);
                let mut actual = existing["value"].clone();
                if let Some(obj) = actual.as_object_mut() {
                    obj.remove("createdAt");
                    obj.remove("$type");
                    let id = Subject::from(&existing);
                    if id.valid() && id.uri == expected && record == actual {
                        return Ok(id);
                    }
                }
            }
        }
        result
    }
}
