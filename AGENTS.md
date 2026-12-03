# Convenciones del proyecto

- Todo lo que ve el usuario va en español: mensajes de error, ayuda de la línea de comandos, documentación. Los errores dicen qué pasó, dónde (con la línea marcada) y, cuando se puede, una ayuda concreta.
- El código del compilador usa nombres en español sin acentos para tipos y funciones (`analizar`, `Posicion`); los comentarios llevan ortografía completa.
- Comentarios solo donde explican el porqué; nada de comentarios que repiten el código.
- Sin dependencias externas salvo acuerdo explícito: el compilador se construye solo con la biblioteca estándar de Rust.
- Cada cambio llega con pruebas. Un error de rustc al compilar código generado es un error de Culebra, nunca del usuario.
- Antes de subir: `cargo fmt`, `cargo clippy --all-targets -- -D warnings` y `cargo test`.
- El plan del proyecto (fases e hitos) está en el documento de diseño de Culebra.
