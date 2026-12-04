//! Errores del compilador, con el formato que ve el usuario.

use std::fmt::Write;

/// Un programa de varios archivos se analiza como uno solo: las líneas del archivo `n` (el
/// principal es el 0) empiezan en `n * LINEAS_POR_ARCHIVO`.
pub const LINEAS_POR_ARCHIVO: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posicion {
    /// Empieza en 1.
    pub linea: usize,
    /// Empieza en 1 y cuenta caracteres, no bytes, para que los acentos no desalineen la marca.
    pub columna: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub mensaje: String,
    pub posicion: Posicion,
    pub ayuda: Option<String>,
}

impl Error {
    pub fn nuevo(mensaje: impl Into<String>, posicion: Posicion) -> Self {
        Error {
            mensaje: mensaje.into(),
            posicion,
            ayuda: None,
        }
    }

    pub fn con_ayuda(mut self, ayuda: impl Into<String>) -> Self {
        self.ayuda = Some(ayuda.into());
        self
    }

    /// Muestra el error con la línea del código y una marca bajo la columna:
    ///
    /// ```text
    /// error: el texto no se cerró
    ///  --> hola.clb:2:14
    ///   |
    /// 2 |     imprimir("hola
    ///   |              ^
    ///   = ayuda: cierra el texto con comillas dobles: "
    /// ```
    pub fn mostrar(&self, fuente: &str, archivo: &str) -> String {
        let Posicion { linea, columna } = self.posicion;
        let numero = linea.to_string();
        let margen = " ".repeat(numero.len());
        let texto_linea = fuente.lines().nth(linea - 1).unwrap_or("");

        let mut salida = String::new();
        let _ = writeln!(salida, "error: {}", self.mensaje);
        let _ = writeln!(salida, "{margen}--> {archivo}:{linea}:{columna}");
        let _ = writeln!(salida, "{margen} |");
        let _ = writeln!(salida, "{numero} | {texto_linea}");
        let _ = writeln!(salida, "{margen} | {}^", " ".repeat(columna - 1));
        if let Some(ayuda) = &self.ayuda {
            let _ = writeln!(salida, "{margen} = ayuda: {ayuda}");
        }
        salida
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_marca_cae_bajo_la_columna_aunque_haya_acentos() {
        let fuente = "función principal():\n    imprimir(\"hola\n";
        let error = Error::nuevo(
            "el texto no se cerró",
            Posicion {
                linea: 2,
                columna: 14,
            },
        )
        .con_ayuda("cierra el texto con comillas dobles: \"");
        let esperado = "\
error: el texto no se cerró
 --> hola.clb:2:14
  |
2 |     imprimir(\"hola
  |              ^
  = ayuda: cierra el texto con comillas dobles: \"
";
        assert_eq!(error.mostrar(fuente, "hola.clb"), esperado);
    }
}
