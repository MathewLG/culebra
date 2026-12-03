# Culebra

Un lenguaje de programación en español, con la comodidad de Python, que compila a Rust.

```
función saludar():
    imprimir("hola, mundo")

función principal():
    saludar()
```

```
$ culebra correr hola.clb
hola, mundo
```

Culebra traduce tu programa a Rust y deja que el compilador de Rust lo convierta en un ejecutable nativo. La meta es que el usuario nunca escriba nada sobre la memoria (`&`, `mut`, tiempos de vida): el compilador decide solo cuándo mover, prestar o contar cada valor.

## Estado

**Fase 0: cimientos.** Ya funciona el camino completo de punta a punta, con un lenguaje mínimo:

- funciones sin parámetros, declaradas con `función` (o `funcion`, sin acento),
- `imprimir` con un texto,
- llamadas entre funciones,
- comentarios con `#` y bloques por sangría de espacios.

Lo que sigue: variables, números, `si`, `mientras` y `para` (fase 1).

## Uso

Necesitas [Rust](https://rustup.rs) instalado: Culebra usa `rustc` para crear el ejecutable.

```
cargo install --path .

culebra correr programa.clb                 # compila y ejecuta
culebra compilar programa.clb -o programa   # crea un ejecutable
culebra ver-rust programa.clb               # muestra el Rust generado
```

Los archivos de Culebra usan la extensión `.clb`.

## Errores en español

Cada error dice qué pasó, dónde y qué hacer:

```
error: el texto no se cerró
 --> roto.clb:2:14
  |
2 |     imprimir("hola
  |              ^
  = ayuda: cierra el texto con comillas dobles: "
```

## Cómo está hecho

```
src/
  lexico.rs      texto → tokens (incluye la sangría)
  sintactico.rs  tokens → árbol del programa
  semantico.rs   revisa nombres y llamadas
  generador.rs   árbol → código Rust
  error.rs       formato de los errores
  main.rs        la herramienta de línea de comandos
```

Para correr las pruebas: `cargo test`.
