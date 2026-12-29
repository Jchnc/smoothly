//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
pub mod blob;
pub mod cut;
pub mod effect;
pub mod gfx;
pub mod glass;
pub mod halo;
pub mod live;
pub mod painter;
pub mod parts;
pub mod path;
pub mod play;
pub mod thumbs;

pub use blob::{Blob, Form};
pub use cut::{Closer, Cut};
pub use gfx::{Gfx, Layer};
pub use glass::{Backdrop, Glass, GlassStyle, Shape, Skin};
pub use halo::{Glow, Halo, Pulse};
pub use painter::{Align, Bitmap, Painter, TextStyle};
pub use path::Path;
pub use thumbs::Thumbs;
