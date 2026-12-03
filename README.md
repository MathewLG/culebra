# Culebra

Un lenguaje de programación en español, con la comodidad de Python, que compila a Rust.

```
función fizzbuzz(n: Entero) -> Texto:
    si n % 15 == 0:
        regresa "FizzBuzz"
    sino si n % 3 == 0:
        regresa "Fizz"
    sino si n % 5 == 0:
        regresa "Buzz"
    sino:
        regresa texto(n)

función principal():
    para i en rango(1, 16):
        imprimir(fizzbuzz(i))
```

```
$ culebra correr fizzbuzz.clb
1
2
Fizz
...
```

Culebra traduce tu programa a Rust y deja que el compilador de Rust lo convierta en un ejecutable nativo. La meta es que el usuario nunca escriba nada sobre la memoria (`&`, `mut`, tiempos de vida): el compilador decide solo cuándo mover, prestar o contar cada valor.

## Estado

**Fase 1: núcleo del lenguaje.** Lo que ya funciona:

- **Tipos:** `Entero` (64 bits), `Decimal`, `Texto` y `Booleano` (`verdadero`, `falso`).
- **Variables:** se crean al asignarlas (`total = 0`) y conservan su tipo. También `+=`, `-=`, `*=` y `/=`.
- **Funciones** con parámetros y tipo de regreso: `función suma(a: Entero, b: Entero) -> Entero:`.
- **Control:** `si`, `sino si`, `sino`, `mientras`, `para i en rango(...)`, `romper` y `continuar`.
- **Operaciones** como en Python: `/` siempre da `Decimal`, `//` redondea hacia abajo y `%` toma el signo del divisor. Un `Entero` se convierte solo a `Decimal` cuando se mezclan.
- **Textos** con expresiones entre llaves: `"tengo {edad} años"`, y `{{` para una llave literal.
- **Funciones integradas:** `imprimir`, `texto`, `entero`, `decimal`, `longitud` y `rango`.
- **Errores al ejecutar en español:** división entre cero y desbordes de `Entero` detienen el programa con un mensaje claro, en lugar de dar un resultado equivocado.

Las palabras clave aceptan acento o no (`función` o `funcion`). Como `y`, `o` y `no` son palabras clave, no se pueden usar como nombres de variable.

Lo que sigue: estructuras, listas, diccionarios y `coincidir` (fase 2).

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
  semantico.rs   revisa nombres y tipos; árbol → representación intermedia
  ir.rs          la representación intermedia, con el tipo de cada expresión
  generador.rs   representación intermedia → código Rust
  error.rs       formato de los errores
  main.rs        la herramienta de línea de comandos
```

Para correr las pruebas: `cargo test`. Las pruebas doradas viven en `tests/programas` (cada `.clb` con su `.salida` esperada) y `tests/errores` (cada `.clb` con el `.error` que debe mostrar). Para agregar un caso basta con crear los archivos.
