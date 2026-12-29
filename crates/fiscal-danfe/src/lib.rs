//! DANFE (printed representation of the NF-e) rendered to PDF from the authorised XML.
//!
//! This crate is a Rust translation of the DANFE layout of the ACBr project and is
//! therefore distributed under the **LGPL-2.1-or-later** (see `NOTICE.md`). The PDF is
//! produced with [`fiscal_pdf`].

pub mod context;
pub mod conversions;
pub mod decimal;
pub mod error;
mod etiqueta;
pub mod evento;
pub mod format;
pub mod model;
mod nfce;
mod nfe;
pub mod options;
mod reader;
mod tipo2;
pub mod xml;

pub use context::DanfeContext;
pub use decimal::Decimal;
pub use error::DanfeError;
pub use etiqueta::render_etiqueta;
pub use evento::{Evento, render_evento, render_evento_xml};
pub use model::Nfe;
pub use nfce::render_nfce;
pub use nfe::{render_danfe, render_danfe_bytes, render_nfe};
pub use options::DanfeOptions;
pub use tipo2::{render_tipo2, render_tipo2_100x150};
