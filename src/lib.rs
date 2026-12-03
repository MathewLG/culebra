//! Culebra: un lenguaje de programación en español que compila a Rust.
//!
//! La tubería es: texto → [`lexico`] → [`sintactico`] → [`semantico`] → [`generador`] → Rust.

pub mod ast;
pub mod error;
pub mod generador;
pub mod lexico;
pub mod semantico;
pub mod sintactico;

use error::Error;

/// Traduce el código de un archivo `.clb` a código Rust. `archivo` solo se usa para los
/// comentarios del código generado.
pub fn compilar_a_rust(fuente: &str, archivo: &str) -> Result<String, Error> {
    let tokens = lexico::analizar(fuente)?;
    let programa = sintactico::analizar(&tokens)?;
    semantico::revisar(&programa)?;
    Ok(generador::generar(&programa, archivo))
}
