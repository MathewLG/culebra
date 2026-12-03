//! Genera el código Rust equivalente a un programa ya revisado.
//!
//! Cada función de Culebra se vuelve una función de Rust con el prefijo `cul_`, para que
//! un nombre como `main`, `loop` o `fn` nunca choque con Rust. Antes de cada sentencia va
//! un comentario con su línea en el archivo `.clb`.

use std::fmt::Write;

use crate::ast::{Expresion, Programa, Sentencia};

pub fn generar(programa: &Programa, archivo: &str) -> String {
    let mut rust = String::new();
    let _ = writeln!(
        rust,
        "// Generado por Culebra {} a partir de {archivo}. No lo edites a mano.",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(
        rust,
        "#![allow(non_snake_case, dead_code, uncommon_codepoints)]"
    );

    for funcion in &programa.funciones {
        let _ = writeln!(rust);
        let _ = writeln!(rust, "fn cul_{}() {{", funcion.nombre);
        for Sentencia::Expresion(expresion) in &funcion.cuerpo {
            let linea = expresion.posicion().linea;
            let _ = writeln!(rust, "    // {archivo}:{linea}");
            let _ = writeln!(rust, "    {};", expresion_rust(expresion));
        }
        let _ = writeln!(rust, "}}");
    }

    let _ = writeln!(rust);
    let _ = writeln!(rust, "fn main() {{");
    let _ = writeln!(rust, "    cul_principal();");
    let _ = writeln!(rust, "}}");
    rust
}

fn expresion_rust(expresion: &Expresion) -> String {
    match expresion {
        // El formato de depuración de Rust produce un literal de texto válido, con los
        // escapes ya resueltos.
        Expresion::Texto { valor, .. } => format!("{valor:?}"),
        Expresion::Llamada {
            nombre, argumentos, ..
        } if nombre == "imprimir" => {
            format!("println!(\"{{}}\", {})", expresion_rust(&argumentos[0]))
        }
        Expresion::Llamada { nombre, .. } => format!("cul_{nombre}()"),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, sintactico};

    fn rust(fuente: &str) -> String {
        generar(
            &sintactico::analizar(&lexico::analizar(fuente).unwrap()).unwrap(),
            "prueba.clb",
        )
    }

    #[test]
    fn hola_mundo() {
        let esperado = format!(
            "\
// Generado por Culebra {} a partir de prueba.clb. No lo edites a mano.
#![allow(non_snake_case, dead_code, uncommon_codepoints)]

fn cul_principal() {{
    // prueba.clb:2
    println!(\"{{}}\", \"hola, mundo\");
}}

fn main() {{
    cul_principal();
}}
",
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(
            rust("función principal():\n    imprimir(\"hola, mundo\")\n"),
            esperado
        );
    }

    #[test]
    fn escapa_comillas_y_saltos() {
        let generado = rust("función principal():\n    imprimir(\"dijo \\\"sí\\\"\\n\")\n");
        assert!(generado.contains(r#"println!("{}", "dijo \"sí\"\n");"#));
    }

    #[test]
    fn llama_a_funciones_propias() {
        let generado =
            rust("función año():\n    imprimir(\"2026\")\nfunción principal():\n    año()\n");
        assert!(generado.contains("fn cul_año() {"));
        assert!(generado.contains("    cul_año();"));
    }
}
