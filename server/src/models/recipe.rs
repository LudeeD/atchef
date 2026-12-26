use crate::models::AuthorInfo;

pub struct Recipe {
    pub id: String,
    pub name: String,
    pub time_ago: String,
}

#[allow(dead_code)]
pub struct RecipeDetail {
    pub id: String,
    pub name: String,
    pub content: String,
    pub portions: u32,
    pub time: u32,
    pub author: AuthorInfo,
    pub time_ago: String,
    pub comments: Vec<Comment>,
    pub description: Option<String>,
    pub prep_time: Option<u32>,
    pub cook_time: Option<u32>,
    pub image_cid: Option<String>,
    pub image_mime_type: Option<String>,
}

#[allow(dead_code)]
pub struct Comment {
    pub id: String,
    pub author: AuthorInfo,
    pub text: String,
    pub time_ago: String,
    pub children: Vec<Comment>,
}

/// CID and MIME type of a recipe record's image, from its JSON blob reference.
pub fn image_ref(image: Option<&serde_json::Value>) -> (Option<String>, Option<String>) {
    let text = |pointer: &str| {
        image
            .and_then(|image| image.pointer(pointer))
            .and_then(|value| value.as_str())
            .map(String::from)
    };
    (text("/ref/$link"), text("/mimeType"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_image_from_blob_reference() {
        let image = serde_json::json!({
            "$type": "blob",
            "ref": { "$link": "bafkreiabc" },
            "mimeType": "image/png",
            "size": 123,
        });
        assert_eq!(image_ref(Some(&image)), (Some("bafkreiabc".into()), Some("image/png".into())));
        assert_eq!(image_ref(None), (None, None));
    }
}
