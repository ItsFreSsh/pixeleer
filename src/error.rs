/// Everything that can go wrong in pixeleer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An option is outside its allowed range.
    #[error("invalid option `{name}`: {reason}")]
    InvalidOption { name: &'static str, reason: String },

    /// The image could not be decoded or encoded.
    #[error(transparent)]
    Image(#[from] image::ImageError),

    /// Writing a PNG failed.
    #[error("png encoding failed: {0}")]
    Png(#[from] png::EncodingError),
}

impl Error {
    pub(crate) fn invalid(name: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidOption {
            name,
            reason: reason.into(),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
