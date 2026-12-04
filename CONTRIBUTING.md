# Cómo contribuir a Culebra

Gracias por querer ayudar. Culebra es un lenguaje en español, así que todo lo que ve quien lo usa también va en español: mensajes de error, ayuda de la línea de comandos y documentación. Los issues y las revisiones pueden ser en español o en inglés.

## Antes de empezar

- Para un cambio grande (una construcción nueva del lenguaje, un módulo de la biblioteca estándar), abre primero un issue y cuenta qué quieres hacer. Así nadie trabaja dos veces en lo mismo.
- Los issues con la etiqueta `buena primera contribución` están pensados para empezar.

## Preparar el entorno

Hace falta Rust estable (https://rustup.rs) y, para las pruebas diferenciales, Python 3.8 o posterior.

```
cargo build
cargo test
```

`culebra doctor` revisa que todo esté instalado.

## Reglas del proyecto

Las convenciones completas están en [AGENTS.md](AGENTS.md). Las más importantes:

- **Cada cambio llega con pruebas.** Un programa nuevo en `tests/programas` con su `.salida`, un error nuevo en `tests/errores` con su `.error`, o una prueba unitaria.
- **Python es la referencia.** Un programa correcto da la misma salida compilado y traducido a Python. Si una construcción entra al lenguaje, `src/python.rs` la traduce y el generador de `tests/aleatorios.rs` la produce.
- **Un error de rustc al compilar el código generado es un error de Culebra**, nunca de quien escribió el programa.
- **Sin dependencias externas** en el compilador, salvo acuerdo explícito en un issue.
- **El código** usa nombres en español sin acentos (`analizar`, `Posicion`); los comentarios llevan ortografía completa y explican el porqué.

Antes de abrir el pull request:

```
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## Pull requests

- Un pull request por tema, con una descripción de qué cambia y por qué.
- `main` está protegida: todo entra por pull request con la integración continua en verde en Linux, macOS y Windows.
- Agrega una línea en la sección "Sin publicar" de [CHANGELOG.md](CHANGELOG.md).

## Licencia

Al contribuir aceptas que tu aporte se publique bajo la misma licencia doble del proyecto: MIT o Apache-2.0, a elección de quien lo use.
