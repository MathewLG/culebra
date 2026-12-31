//! Genera programas de Culebra válidos al azar, los compila con rustc y los ejecuta.
//!
//! Cada programa está bien tipado por construcción, así que Culebra debe aceptarlo, el Rust
//! que genere debe compilar y el ejecutable debe terminar: o con éxito, o con un error de
//! ejecución en español (un desborde o una división entre cero son resultados válidos).
//!
//! Para que todo programa termine: las funciones solo llaman a funciones definidas antes
//! (no hay recursión), los rangos son cortos y cada `mientras` es un contador que avanza
//! al inicio de su cuerpo, de modo que un `continuar` no lo deja girando para siempre.
//!
//! Si hay Python, cada programa también se traduce a Python y las dos versiones deben
//! imprimir exactamente lo mismo: es la prueba diferencial del compilador.
//!
//! `CULEBRA_ALEATORIOS` cambia cuántos programas se generan; `CULEBRA_SEMILLA` repite uno.

mod comun;

use std::fmt::Write;
use std::time::Duration;

use comun::Azar;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tipo {
    Entero,
    Decimal,
    Texto,
    Booleano,
    ListaEntero,
    ListaTexto,
    /// La estructura `Caja` que todo programa generado define.
    Caja,
    OpcionEntero,
    ResultadoEntero,
    /// La enumeración `Color` que todo programa generado define.
    Color,
    Diccionario,
    /// `Tupla[Entero, Texto]`
    Par,
}

const TIPOS: [Tipo; 4] = [Tipo::Entero, Tipo::Decimal, Tipo::Texto, Tipo::Booleano];

const TODOS: [Tipo; 12] = [
    Tipo::Par,
    Tipo::Diccionario,
    Tipo::Entero,
    Tipo::Decimal,
    Tipo::Texto,
    Tipo::Booleano,
    Tipo::ListaEntero,
    Tipo::ListaTexto,
    Tipo::Caja,
    Tipo::OpcionEntero,
    Tipo::ResultadoEntero,
    Tipo::Color,
];

/// Las listas generadas nunca quedan vacías (no se usa `sacar` ni `limpiar`), así que
/// `lista[0]` y `lista[-1]` siempre existen.
const ESTRUCTURA: &str = "\
estructura Caja:
    n: Entero
    t: Texto
    l: Lista[Entero]

    función total(yo, k: Entero) -> Entero:
        regresa yo.n + k * longitud(yo.l)

    función crecer(yo, k: Entero):
        yo.l.agregar(k)
        yo.n = yo.n + 1
";

/// Tipos y funciones fijos al inicio de cada programa: `cuarto` usa `?`.
const PRELUDIO: &str = "\
enumeración Color:
    Rojo
    Mezcla(a: Entero, b: Texto)

función mitad(n: Entero) -> Resultado[Entero, Texto]:
    si n % 2 == 0:
        regresa ok(n // 2)
    regresa error(\"impar\")

función cuarto(n: Entero) -> Resultado[Entero, Texto]:
    m = mitad(n)?
    regresa mitad(m)

función aplicar(f: Función[Entero, Entero], x: Entero) -> Entero:
    regresa f(x)
";

impl Tipo {
    fn nombre(self) -> &'static str {
        match self {
            Tipo::Entero => "Entero",
            Tipo::Decimal => "Decimal",
            Tipo::Texto => "Texto",
            Tipo::Booleano => "Booleano",
            Tipo::ListaEntero => "Lista[Entero]",
            Tipo::ListaTexto => "Lista[Texto]",
            Tipo::Caja => "Caja",
            Tipo::OpcionEntero => "Opción[Entero]",
            Tipo::ResultadoEntero => "Resultado[Entero, Texto]",
            Tipo::Color => "Color",
            Tipo::Diccionario => "Diccionario[Texto, Entero]",
            Tipo::Par => "Tupla[Entero, Texto]",
        }
    }
}

/// Nombres válidos en Culebra que chocan con algo de Rust o del código generado. El
/// generador de Rust tiene que renombrarlos sin que el usuario lo note.
const NOMBRES_PELIGROSOS: &[&str] = &[
    "fn",
    "match",
    "loop",
    "type",
    "impl",
    "struct",
    "move",
    "ref",
    "self",
    "Self",
    "crate",
    "super",
    "async",
    "await",
    "dyn",
    "box",
    "main",
    "Rc",
    "cul_a",
    "culebra_b",
    "año",
    "número",
    "pingüino",
    "_",
    "_x",
    "i64",
    "String",
    "println",
    "panic",
];

struct Variable {
    nombre: String,
    tipo: Tipo,
    /// Los contadores de los ciclos no se reasignan: así se garantiza que terminen.
    fija: bool,
}

struct Firma {
    nombre: String,
    parametros: Vec<Tipo>,
    retorno: Option<Tipo>,
}

struct Generador {
    azar: Azar,
    salida: String,
    funciones: Vec<Firma>,
    ambitos: Vec<Vec<Variable>>,
    usados: Vec<String>,
    contador: usize,
    ciclos: usize,
    retorno: Option<Tipo>,
    /// Fuera de `principal` no se llama a funciones dentro de ciclos, para que el costo
    /// total del programa no crezca de forma exponencial.
    llamadas_en_ciclos: bool,
    /// Solo algunos programas usan los valores extremos: casi cualquier operación con ellos
    /// se desborda, y el resto del programa ya no se ejecutaría.
    extremos: bool,
    /// Las constantes del nivel superior: `K1 = 3 * 2`.
    constantes: Vec<(String, Tipo)>,
    /// Dentro de una función anónima no se crea otra: Culebra no las anida.
    en_anonima: bool,
}

impl Generador {
    fn nuevo(semilla: u64) -> Self {
        let mut azar = Azar::nuevo(semilla);
        let extremos = azar.probabilidad(20);
        Generador {
            azar,
            extremos,
            salida: String::new(),
            funciones: Vec::new(),
            ambitos: Vec::new(),
            usados: Vec::new(),
            contador: 0,
            ciclos: 0,
            retorno: None,
            llamadas_en_ciclos: false,
            constantes: Vec::new(),
            en_anonima: false,
        }
    }

    fn nombre_nuevo(&mut self, prefijo: &str) -> String {
        if self.azar.probabilidad(15) {
            let candidato = *self.azar.elegir(NOMBRES_PELIGROSOS);
            if !self.usados.iter().any(|usado| usado == candidato) {
                self.usados.push(candidato.to_string());
                return candidato.to_string();
            }
        }
        self.contador += 1;
        let nombre = format!("{prefijo}{}", self.contador);
        self.usados.push(nombre.clone());
        nombre
    }

    /// Un nombre sin los nombres peligrosos: en un patrón, `_` significa "ignorar el dato".
    fn nombre_comun(&mut self, prefijo: &str) -> String {
        self.contador += 1;
        format!("{prefijo}{}", self.contador)
    }

    fn visibles(&self, tipo: Tipo, asignables: bool) -> Vec<String> {
        self.ambitos
            .iter()
            .flatten()
            .filter(|v| v.tipo == tipo && !(asignables && v.fija))
            .map(|v| v.nombre.clone())
            .collect()
    }

    fn declarar(&mut self, nombre: String, tipo: Tipo, fija: bool) {
        self.ambitos
            .last_mut()
            .expect("sin ámbito")
            .push(Variable { nombre, tipo, fija });
    }

    fn linea(&mut self, sangria: usize, texto: &str) {
        let _ = writeln!(self.salida, "{}{texto}", "    ".repeat(sangria));
    }

    fn programa(mut self) -> String {
        self.salida.push_str(ESTRUCTURA);
        self.salida.push_str(PRELUDIO);
        for _ in 0..self.azar.hasta(4) {
            self.constante();
        }
        for _ in 0..self.azar.hasta(4) {
            self.funcion();
        }
        self.llamadas_en_ciclos = true;
        self.retorno = None;
        self.linea(0, "función principal():");
        self.ambitos.push(Vec::new());
        // Un diccionario desde el principio: sin él, casi ningún programa lo actualiza.
        if self.azar.probabilidad(50) {
            let nombre = self.nombre_nuevo("v");
            self.linea(1, &format!("{nombre} = {{\"a\": 1, \"b\": 2}}"));
            self.declarar(nombre, Tipo::Diccionario, false);
        }
        self.bloque_azar(1, 4, 8);
        self.ambitos.pop();
        self.salida
    }

    /// Una constante hecha de literales y de las constantes anteriores.
    fn constante(&mut self) {
        let tipo = *self.azar.elegir(&TIPOS);
        let anteriores: Vec<String> = self
            .constantes
            .iter()
            .filter(|(_, t)| *t == tipo)
            .map(|(n, _)| n.clone())
            .collect();
        let parte = |generador: &mut Generador| {
            if !anteriores.is_empty() && generador.azar.probabilidad(50) {
                generador.azar.elegir(&anteriores).clone()
            } else {
                generador.hoja(tipo)
            }
        };
        let valor = match tipo {
            Tipo::Entero | Tipo::Decimal if self.azar.probabilidad(60) => {
                let operador = *self.azar.elegir(&["+", "-", "*"]);
                let a = parte(self);
                let b = parte(self);
                format!("{a} {operador} {b}")
            }
            Tipo::Texto if self.azar.probabilidad(50) => {
                let a = parte(self);
                let b = parte(self);
                format!("{a} + {b}")
            }
            Tipo::Booleano if self.azar.probabilidad(50) => format!("no {}", parte(self)),
            _ => parte(self),
        };
        self.contador += 1;
        let nombre = format!("K{}", self.contador);
        self.linea(0, &format!("{nombre} = {valor}"));
        self.constantes.push((nombre, tipo));
    }

    fn funcion(&mut self) {
        let nombre = self.nombre_nuevo("f");
        let mut parametros = Vec::new();
        let mut variables = Vec::new();
        for _ in 0..self.azar.hasta(4) {
            let tipo = *self.azar.elegir(&TODOS);
            let parametro = self.nombre_nuevo("p");
            parametros.push(format!("{parametro}: {}", tipo.nombre()));
            variables.push(Variable {
                nombre: parametro,
                tipo,
                fija: false,
            });
        }
        let retorno = self
            .azar
            .probabilidad(75)
            .then(|| *self.azar.elegir(&TODOS));
        let flecha = retorno
            .map(|t| format!(" -> {}", t.nombre()))
            .unwrap_or_default();
        let encabezado = format!("función {nombre}({}){flecha}:", parametros.join(", "));
        self.linea(0, &encabezado);

        self.retorno = retorno;
        self.ambitos.push(variables);
        let tipos = self.ambitos[0].iter().map(|v| v.tipo).collect();
        self.bloque_azar(1, 1, 6);
        if let Some(tipo) = retorno {
            let valor = self.expresion(tipo, 3);
            self.linea(1, &format!("regresa {valor}"));
        }
        self.ambitos.pop();
        self.funciones.push(Firma {
            nombre,
            parametros: tipos,
            retorno,
        });
    }

    fn bloque(&mut self, sangria: usize, cantidad: usize) {
        for _ in 0..cantidad {
            self.sentencia(sangria);
        }
    }

    fn bloque_azar(&mut self, sangria: usize, minimo: usize, extra: usize) {
        let cantidad = minimo + self.azar.hasta(extra);
        self.bloque(sangria, cantidad);
    }

    fn bloque_anidado(&mut self, sangria: usize) {
        self.ambitos.push(Vec::new());
        self.bloque_azar(sangria, 1, 3);
        self.ambitos.pop();
    }

    fn sentencia(&mut self, sangria: usize) {
        let pares = self.visibles(Tipo::Par, false);
        if !pares.is_empty() && self.azar.probabilidad(4) {
            let par = self.azar.elegir(&pares).clone();
            // Sin nombres peligrosos: en una tupla, `_` descarta el elemento.
            let a = self.nombre_comun("v");
            let b = self.nombre_comun("v");
            // A veces se reparte a mano con los nombres al revés, para probar el intercambio.
            if self.azar.probabilidad(30) {
                self.linea(sangria, &format!("{b}, {a} = {par}[-1], {par}[0]"));
            } else {
                self.linea(sangria, &format!("{a}, {b} = {par}"));
            }
            self.declarar(a, Tipo::Entero, false);
            self.declarar(b, Tipo::Texto, false);
            return;
        }
        let cajas = self.visibles(Tipo::Caja, false);
        if !cajas.is_empty() && self.azar.probabilidad(4) {
            let caja = self.azar.elegir(&cajas).clone();
            let k = self.expresion(Tipo::Entero, 2);
            self.linea(sangria, &format!("{caja}.crecer({k})"));
            return;
        }
        let anidar = sangria < 4;
        match self.azar.hasta(18) {
            0..=2 => {
                let tipo = *self.azar.elegir(&TODOS);
                let nombre = self.nombre_nuevo("v");
                // `nada`, `ok` y `error` necesitan que el tipo esté escrito.
                let (valor, anotacion) = match tipo {
                    Tipo::OpcionEntero if self.azar.probabilidad(40) => ("nada".to_string(), true),
                    Tipo::ResultadoEntero if self.azar.probabilidad(50) => {
                        let valor = if self.azar.probabilidad(50) {
                            format!("ok({})", self.expresion(Tipo::Entero, 2))
                        } else {
                            format!("error({})", self.expresion(Tipo::Texto, 2))
                        };
                        (valor, true)
                    }
                    _ => (self.expresion(tipo, 3), self.azar.probabilidad(10)),
                };
                if anotacion {
                    self.linea(sangria, &format!("{nombre}: {} = {valor}", tipo.nombre()));
                } else {
                    self.linea(sangria, &format!("{nombre} = {valor}"));
                }
                self.declarar(nombre, tipo, false);
            }
            3 => {
                let tipo = *self.azar.elegir(&TODOS);
                let candidatas = self.visibles(tipo, true);
                if candidatas.is_empty() {
                    return self.imprimir(sangria);
                }
                let nombre = self.azar.elegir(&candidatas).clone();
                let operadores: &[&str] = match tipo {
                    Tipo::Entero => &["=", "+=", "-=", "*=", "//=", "%="],
                    Tipo::Decimal => &["=", "+=", "-=", "*=", "/="],
                    Tipo::Texto => &["=", "+="],
                    _ => &["="],
                };
                let operador = *self.azar.elegir(operadores);
                let valor = self.lado_derecho(operador.trim_end_matches('='), tipo, 2);
                self.linea(sangria, &format!("{nombre} {operador} {valor}"));
            }
            4 | 5 => self.imprimir(sangria),
            6 if anidar => {
                let condicion = self.expresion(Tipo::Booleano, 3);
                self.linea(sangria, &format!("si {condicion}:"));
                self.bloque_anidado(sangria + 1);
                for _ in 0..self.azar.hasta(3) {
                    let condicion = self.expresion(Tipo::Booleano, 2);
                    self.linea(sangria, &format!("sino si {condicion}:"));
                    self.bloque_anidado(sangria + 1);
                }
                if self.azar.probabilidad(50) {
                    self.linea(sangria, "sino:");
                    self.bloque_anidado(sangria + 1);
                }
            }
            7 if anidar && self.ciclos < 2 => self.para(sangria),
            8 if anidar && self.ciclos < 2 => self.mientras(sangria),
            9 if self.ciclos > 0 => {
                let condicion = self.expresion(Tipo::Booleano, 2);
                let salto = if self.azar.probabilidad(50) {
                    "romper"
                } else {
                    "continuar"
                };
                self.linea(sangria, &format!("si {condicion}:"));
                self.linea(sangria + 1, salto);
            }
            10 if self.retorno.is_some() && anidar => {
                let condicion = self.expresion(Tipo::Booleano, 2);
                let tipo = self.retorno.expect("hay retorno");
                let valor = self.expresion(tipo, 2);
                self.linea(sangria, &format!("si {condicion}:"));
                self.linea(sangria + 1, &format!("regresa {valor}"));
            }
            11 => {
                let sin_retorno: Vec<usize> = (0..self.funciones.len())
                    .filter(|&i| self.funciones[i].retorno.is_none())
                    .collect();
                if sin_retorno.is_empty() || !self.puede_llamar() {
                    return self.imprimir(sangria);
                }
                let indice = *self.azar.elegir(&sin_retorno);
                let llamada = self.llamada(indice, 2);
                self.linea(sangria, &llamada);
            }
            12 | 13 => self.cambiar_coleccion(sangria),
            14 if anidar && self.ciclos < 2 => self.para_en(sangria),
            15 | 16 if anidar => self.coincidir(sangria),
            17 if anidar && self.ciclos == 0 => self.para_repartible(sangria),
            _ => self.imprimir(sangria),
        }
    }

    /// Cambia una lista o una caja que ya existe.
    fn cambiar_coleccion(&mut self, sangria: usize) {
        let tipo = *self.azar.elegir(&[
            Tipo::ListaEntero,
            Tipo::ListaTexto,
            Tipo::Caja,
            Tipo::Diccionario,
        ]);
        let candidatas = self.visibles(tipo, false);
        if candidatas.is_empty() {
            return self.imprimir(sangria);
        }
        let nombre = self.azar.elegir(&candidatas).clone();
        let linea = match tipo {
            Tipo::Diccionario => {
                let clave = self.expresion(Tipo::Texto, 2);
                match self.azar.hasta(5) {
                    0 => format!("{nombre}[{clave}] = {}", self.expresion(Tipo::Entero, 2)),
                    1 => format!(
                        "{nombre}[{clave}] = {nombre}.obtener({clave}, 0) + {}",
                        self.expresion(Tipo::Entero, 1)
                    ),
                    // Con una clave y valores sencillos, el generador de Rust actualiza el
                    // diccionario con una sola búsqueda.
                    2 => {
                        let clave = self.hoja(Tipo::Texto);
                        let otro = self.hoja(Tipo::Entero);
                        let operador = *self.azar.elegir(&["+", "-", "*"]);
                        let valor = self.hoja(Tipo::Entero);
                        format!(
                            "{nombre}[{clave}] = {nombre}.obtener({clave}, {otro}) {operador} {valor}"
                        )
                    }
                    3 => {
                        let operador = *self.azar.elegir(&["+=", "-=", "*=", "//=", "%="]);
                        let valor =
                            self.lado_derecho(operador.trim_end_matches('='), Tipo::Entero, 0);
                        format!("{nombre}[\"a\"] {operador} {valor}")
                    }
                    _ => {
                        let lista = self.expresion(Tipo::ListaTexto, 1);
                        let descendente = self.expresion(Tipo::Booleano, 1);
                        format!(
                            "{lista}.ordenar(por = t => longitud(t), descendente = {descendente})"
                        )
                    }
                }
            }
            Tipo::Caja => match self.azar.hasta(4) {
                0 => {
                    let operador = *self.azar.elegir(&["=", "+=", "-=", "*=", "//=", "%="]);
                    let valor = self.lado_derecho(operador.trim_end_matches('='), Tipo::Entero, 2);
                    format!("{nombre}.n {operador} {valor}")
                }
                1 => format!("{nombre}.t += {}", self.expresion(Tipo::Texto, 2)),
                2 => format!("{nombre}.l.agregar({})", self.expresion(Tipo::Entero, 2)),
                _ => format!("{nombre}.l[-1] = {}", self.expresion(Tipo::Entero, 2)),
            },
            _ => {
                let elemento = if tipo == Tipo::ListaEntero {
                    Tipo::Entero
                } else {
                    Tipo::Texto
                };
                match self.azar.hasta(5) {
                    0 | 1 => format!("{nombre}.agregar({})", self.expresion(elemento, 2)),
                    2 => format!("{nombre}.ordenar()"),
                    3 => format!("{nombre}[0] = {}", self.expresion(elemento, 2)),
                    _ => format!("{nombre}[-1] += {}", self.expresion(elemento, 2)),
                }
            }
        };
        self.linea(sangria, &linea);
    }

    fn coincidir(&mut self, sangria: usize) {
        let tipo = *self.azar.elegir(&[
            Tipo::Color,
            Tipo::OpcionEntero,
            Tipo::ResultadoEntero,
            Tipo::Entero,
            Tipo::Texto,
        ]);
        let valor = self.expresion(tipo, 2);
        self.linea(sangria, &format!("coincidir {valor}:"));
        let casos: Vec<(String, Vec<(String, Tipo)>)> = match tipo {
            Tipo::Color => {
                let a = self.nombre_comun("a");
                let mut casos = vec![("Rojo".to_string(), vec![])];
                if self.azar.probabilidad(50) {
                    casos.push((format!("Mezcla({a}, _)"), vec![(a, Tipo::Entero)]));
                } else {
                    let b = self.nombre_comun("b");
                    casos.push((
                        format!("Color.Mezcla({a}, {b})"),
                        vec![(a, Tipo::Entero), (b, Tipo::Texto)],
                    ));
                }
                casos
            }
            Tipo::OpcionEntero => {
                let x = self.nombre_comun("x");
                vec![
                    ("nada".to_string(), vec![]),
                    (format!("algo({x})"), vec![(x, Tipo::Entero)]),
                ]
            }
            Tipo::ResultadoEntero => {
                let x = self.nombre_comun("x");
                let e = self.nombre_comun("e");
                vec![
                    (format!("ok({x})"), vec![(x, Tipo::Entero)]),
                    (format!("error({e})"), vec![(e, Tipo::Texto)]),
                ]
            }
            Tipo::Entero => vec![
                ("0".to_string(), vec![]),
                ("-1".to_string(), vec![]),
                ("_".to_string(), vec![]),
            ],
            _ => vec![("\"hola\"".to_string(), vec![]), ("_".to_string(), vec![])],
        };
        for (patron, variables) in casos {
            self.linea(sangria + 1, &format!("caso {patron}:"));
            self.ambitos.push(Vec::new());
            for (nombre, tipo) in variables {
                self.declarar(nombre, tipo, false);
            }
            self.bloque_azar(sangria + 2, 1, 2);
            self.ambitos.pop();
        }
    }

    /// Recorre una copia de una lista, para que el cuerpo pueda agregarle elementos sin
    /// que el ciclo crezca para siempre.
    fn para_en(&mut self, sangria: usize) {
        let tipo = *self.azar.elegir(&[Tipo::ListaEntero, Tipo::ListaTexto]);
        let lista = self.expresion(tipo, 1);
        let variable = self.nombre_nuevo("x");
        self.linea(sangria, &format!("para {variable} en ({lista}).copiar():"));
        self.ciclos += 1;
        self.ambitos.push(Vec::new());
        let elemento = if tipo == Tipo::ListaEntero {
            Tipo::Entero
        } else {
            Tipo::Texto
        };
        self.declarar(variable, elemento, false);
        self.bloque_azar(sangria + 1, 1, 3);
        self.ambitos.pop();
        self.ciclos -= 1;
    }

    fn imprimir(&mut self, sangria: usize) {
        let argumentos: Vec<String> = (0..self.azar.hasta(4))
            .map(|_| {
                let tipo = *self.azar.elegir(&TODOS);
                self.expresion(tipo, 3)
            })
            .collect();
        self.linea(sangria, &format!("imprimir({})", argumentos.join(", ")));
    }

    fn para(&mut self, sangria: usize) {
        let variable = self.nombre_nuevo("i");
        let inicio = self.azar.hasta(10) as i64 - 3;
        let fin = inicio + self.azar.hasta(9) as i64 - 2;
        let rango = match self.azar.hasta(3) {
            0 => format!("rango({fin})"),
            1 => format!("rango({inicio}, {fin})"),
            _ => {
                let paso = *self.azar.elegir(&[-3, -2, -1, 1, 2, 3]);
                format!("rango({inicio}, {fin}, {paso})")
            }
        };
        self.linea(sangria, &format!("para {variable} en {rango}:"));
        self.ciclos += 1;
        self.ambitos.push(Vec::new());
        self.declarar(variable, Tipo::Entero, true);
        self.bloque_azar(sangria + 1, 1, 3);
        self.ambitos.pop();
        self.ciclos -= 1;
    }

    /// Un ciclo con la forma que el compilador puede repartir entre núcleos: cada vuelta
    /// calcula con números y guarda su resultado en `lista[i]`. Si la expresión al azar usa
    /// algo que no se puede compartir entre hilos, el ciclo va en secuencia: también sirve.
    fn para_repartible(&mut self, sangria: usize) {
        let lista = self.nombre_nuevo("r");
        let vueltas = 1 + self.azar.hasta(12);
        let relleno = self.nombre_comun("k");
        self.linea(
            sangria,
            &format!("{lista} = [0 para {relleno} en rango({vueltas})]"),
        );
        let variable = self.nombre_nuevo("i");
        let secuencia = if self.azar.probabilidad(20) {
            " en secuencia"
        } else {
            ""
        };
        self.linea(
            sangria,
            &format!("para {variable} en rango({vueltas}){secuencia}:"),
        );
        self.ciclos += 1;
        self.ambitos.push(Vec::new());
        self.declarar(variable.clone(), Tipo::Entero, true);
        let acumulado = self.nombre_nuevo("a");
        let inicial = self.expresion(Tipo::Entero, 2);
        self.linea(sangria + 1, &format!("{acumulado} = {inicial}"));
        self.declarar(acumulado.clone(), Tipo::Entero, false);
        let interna = self.nombre_nuevo("j");
        let internas = self.azar.hasta(5);
        self.linea(
            sangria + 1,
            &format!("para {interna} en rango({internas}):"),
        );
        self.ambitos.push(Vec::new());
        self.declarar(interna, Tipo::Entero, true);
        let suma = self.expresion(Tipo::Entero, 2);
        self.linea(sangria + 2, &format!("{acumulado} += {suma}"));
        self.ambitos.pop();
        // A veces la vuelta acumula en una variable de afuera en lugar de escribir su
        // elemento: también se reparte, y se acumula en orden.
        let total = self
            .azar
            .probabilidad(40)
            .then(|| self.nombre_comun("total"));
        match &total {
            Some(total) => {
                let operador = *self.azar.elegir(&["+=", "-=", "*="]);
                self.linea(sangria + 1, &format!("{total} {operador} {acumulado}"));
            }
            None => self.linea(sangria + 1, &format!("{lista}[{variable}] = {acumulado}")),
        }
        self.ambitos.pop();
        self.ciclos -= 1;
        if let Some(total) = total {
            // El total se crea antes del ciclo: se inserta su línea arriba del `para`.
            let encabezado = format!(
                "{}para {variable} en rango({vueltas}){secuencia}:\n",
                "    ".repeat(sangria)
            );
            let inicio = self
                .salida
                .rfind(&encabezado)
                .expect("el ciclo se acaba de escribir");
            let valor = *self.azar.elegir(&["0", "1", "-3"]);
            self.salida.insert_str(
                inicio,
                &format!("{}{total} = {valor}\n", "    ".repeat(sangria)),
            );
            self.linea(sangria, &format!("imprimir({total})"));
            self.declarar(total, Tipo::Entero, false);
        }
        self.declarar(lista, Tipo::ListaEntero, false);
    }

    fn mientras(&mut self, sangria: usize) {
        let contador = self.nombre_nuevo("c");
        let vueltas = self.azar.hasta(8);
        self.linea(sangria, &format!("{contador} = 0"));
        self.declarar(contador.clone(), Tipo::Entero, true);
        self.linea(sangria, &format!("mientras {contador} < {vueltas}:"));
        self.linea(sangria + 1, &format!("{contador} += 1"));
        self.ciclos += 1;
        self.bloque_anidado(sangria + 1);
        self.ciclos -= 1;
    }

    fn puede_llamar(&self) -> bool {
        self.ciclos == 0 || self.llamadas_en_ciclos
    }

    fn llamada(&mut self, indice: usize, profundidad: usize) -> String {
        let parametros = self.funciones[indice].parametros.clone();
        let argumentos: Vec<String> = parametros
            .iter()
            .map(|&tipo| self.expresion(tipo, profundidad))
            .collect();
        format!(
            "{}({})",
            self.funciones[indice].nombre,
            argumentos.join(", ")
        )
    }

    fn expresion(&mut self, tipo: Tipo, profundidad: usize) -> String {
        if profundidad == 0 || self.azar.probabilidad(30) {
            return self.hoja(tipo);
        }
        let p = profundidad - 1;
        if self.azar.probabilidad(15) && self.puede_llamar() {
            let candidatas: Vec<usize> = (0..self.funciones.len())
                .filter(|&i| self.funciones[i].retorno == Some(tipo))
                .collect();
            if !candidatas.is_empty() {
                let indice = *self.azar.elegir(&candidatas);
                return self.llamada(indice, p);
            }
        }
        if tipo == Tipo::Entero
            && self.azar.probabilidad(4)
            && !(self.en_anonima
                && self
                    .funciones
                    .iter()
                    .all(|f| f.parametros != [Tipo::Entero] || f.retorno != Some(Tipo::Entero)))
        {
            let argumento = self.expresion(Tipo::Entero, p);
            // Una función con nombre que recibe y regresa un Entero, o una anónima cuyo
            // cuerpo solo ve su parámetro (así nunca captura una variable que cambie).
            let candidatas: Vec<String> = self
                .funciones
                .iter()
                .filter(|f| f.parametros == [Tipo::Entero] && f.retorno == Some(Tipo::Entero))
                .map(|f| f.nombre.clone())
                .collect();
            let funcion =
                if !candidatas.is_empty() && (self.en_anonima || self.azar.probabilidad(40)) {
                    self.azar.elegir(&candidatas).clone()
                } else {
                    let parametro = self.nombre_comun("x");
                    let afuera = std::mem::replace(
                        &mut self.ambitos,
                        vec![vec![Variable {
                            nombre: parametro.clone(),
                            tipo: Tipo::Entero,
                            fija: true,
                        }]],
                    );
                    self.en_anonima = true;
                    let cuerpo = self.expresion(Tipo::Entero, p);
                    self.en_anonima = false;
                    self.ambitos = afuera;
                    format!("{parametro} => {cuerpo}")
                };
            return format!("aplicar({funcion}, {argumento})");
        }
        if matches!(tipo, Tipo::Entero | Tipo::Texto) && self.azar.probabilidad(5) {
            let indice = if tipo == Tipo::Entero { "0" } else { "-1" };
            return format!("{}[{indice}]", self.expresion(Tipo::Par, p));
        }
        if tipo == Tipo::Entero && self.azar.probabilidad(5) {
            let caja = self.expresion(Tipo::Caja, p);
            let k = self.expresion(Tipo::Entero, p);
            return format!("{caja}.total({k})");
        }
        match tipo {
            Tipo::Entero => match self.azar.hasta(14) {
                12 => match self.azar.hasta(4) {
                    0 => format!("abs({})", self.expresion(Tipo::Entero, p)),
                    1 => {
                        let funcion = *self.azar.elegir(&["max", "min"]);
                        let a = self.expresion(Tipo::Entero, p);
                        let b = self.expresion(Tipo::Entero, p);
                        format!("{funcion}({a}, {b})")
                    }
                    2 => format!("suma({})", self.expresion(Tipo::ListaEntero, p)),
                    _ => format!("max({})", self.expresion(Tipo::ListaEntero, p)),
                },
                13 => format!("redondear({})", self.expresion(Tipo::Decimal, p)),
                0 => format!("(-{})", self.expresion(Tipo::Entero, p)),
                1 => format!("entero({})", self.expresion(Tipo::Decimal, p)),
                2 => format!("longitud({})", self.expresion(Tipo::Texto, p)),
                3 => format!("longitud({})", self.expresion(Tipo::ListaTexto, p)),
                4 => {
                    let indice = *self.azar.elegir(&["0", "-1"]);
                    format!("{}[{indice}]", self.expresion(Tipo::ListaEntero, p))
                }
                5 => {
                    let lista = self.expresion(Tipo::ListaEntero, p);
                    format!("{lista}.contar({})", self.expresion(Tipo::Entero, p))
                }
                6 => format!("{}.n", self.expresion(Tipo::Caja, p)),
                8 => {
                    let diccionario = self.expresion(Tipo::Diccionario, p);
                    if self.azar.probabilidad(50) {
                        format!("longitud({diccionario})")
                    } else {
                        let clave = self.expresion(Tipo::Texto, p);
                        let otro = self.expresion(Tipo::Entero, p);
                        format!("{diccionario}.obtener({clave}, {otro})")
                    }
                }
                7 => {
                    let tipo = *self
                        .azar
                        .elegir(&[Tipo::OpcionEntero, Tipo::ResultadoEntero]);
                    let valor = self.expresion(tipo, p);
                    format!("{valor}.valor_o({})", self.expresion(Tipo::Entero, p))
                }
                _ => {
                    let operador = *self.azar.elegir(&["+", "-", "*", "//", "%", "**"]);
                    let a = self.expresion(Tipo::Entero, p);
                    // Exponentes chicos: con uno al azar casi toda potencia se desborda.
                    let b = if operador == "**" {
                        self.azar.elegir(&["0", "1", "2", "3"]).to_string()
                    } else {
                        self.lado_derecho(operador, Tipo::Entero, p)
                    };
                    format!("({a} {operador} {b})")
                }
            },
            Tipo::Decimal => match self.azar.hasta(5) {
                0 => format!("(-{})", self.expresion(Tipo::Decimal, p)),
                1 if self.azar.probabilidad(30) => {
                    let exponente = *self.azar.elegir(&["0.5", "2", "-1.5", "3.0"]);
                    format!("({} ** {exponente})", self.expresion(Tipo::Decimal, p))
                }
                1 => format!("decimal({})", self.expresion(Tipo::Entero, p)),
                2 => {
                    let a = self.numero(p);
                    let tipo = *self.azar.elegir(&[Tipo::Entero, Tipo::Decimal]);
                    let b = self.lado_derecho("/", tipo, p);
                    format!("({a} / {b})")
                }
                _ => {
                    let operador = *self.azar.elegir(&["+", "-", "*", "//", "%"]);
                    // Al menos un lado Decimal para que el resultado sea Decimal.
                    let a = self.expresion(Tipo::Decimal, p);
                    let tipo = *self.azar.elegir(&[Tipo::Entero, Tipo::Decimal]);
                    let b = self.lado_derecho(operador, tipo, p);
                    if self.azar.probabilidad(50) || es_division(operador) {
                        format!("({a} {operador} {b})")
                    } else {
                        format!("({b} {operador} {a})")
                    }
                }
            },
            Tipo::Texto => match self.azar.hasta(8) {
                0 => {
                    let otro = *self.azar.elegir(&TODOS);
                    format!("texto({})", self.expresion(otro, p))
                }
                1 => self.texto_con_llaves(),
                2 => format!("{}[0]", self.expresion(Tipo::ListaTexto, p)),
                3 => format!("\"-\".unir({})", self.expresion(Tipo::ListaTexto, p)),
                4 => format!("{}.t", self.expresion(Tipo::Caja, p)),
                5 => {
                    let metodo = *self.azar.elegir(&["minúsculas", "mayusculas", "recortar"]);
                    format!("{}.{metodo}()", self.expresion(Tipo::Texto, p))
                }
                _ => {
                    let a = self.expresion(Tipo::Texto, p);
                    let b = self.expresion(Tipo::Texto, p);
                    format!("({a} + {b})")
                }
            },
            Tipo::Booleano => match self.azar.hasta(8) {
                0 => format!("(no {})", self.expresion(Tipo::Booleano, p)),
                4 => {
                    let (tipo, metodo) = *self.azar.elegir(&[
                        (Tipo::OpcionEntero, "es_algo"),
                        (Tipo::OpcionEntero, "es_nada"),
                        (Tipo::ResultadoEntero, "es_ok"),
                        (Tipo::ResultadoEntero, "es_error"),
                    ]);
                    // Sin entrada estándar, leer_línea() siempre da nada.
                    if self.azar.probabilidad(10) {
                        return format!("leer_línea().{metodo}()")
                            .replace("es_ok", "es_algo")
                            .replace("es_error", "es_nada");
                    }
                    format!("{}.{metodo}()", self.expresion(tipo, p))
                }
                5 => {
                    let operador = *self.azar.elegir(&["en", "no en"]);
                    let elemento = self.expresion(Tipo::Entero, p);
                    let lista = self.expresion(Tipo::ListaEntero, p);
                    format!("({elemento} {operador} {lista})")
                }
                6 => {
                    let tipo = *self.azar.elegir(&[
                        Tipo::ListaTexto,
                        Tipo::Caja,
                        Tipo::OpcionEntero,
                        Tipo::ResultadoEntero,
                        Tipo::Color,
                    ]);
                    let operador = *self.azar.elegir(&["==", "!="]);
                    let a = self.expresion(tipo, p);
                    let b = self.expresion(tipo, p);
                    format!("({a} {operador} {b})")
                }
                1 => {
                    let operador = *self.azar.elegir(&["y", "o", "==", "!="]);
                    let a = self.expresion(Tipo::Booleano, p);
                    let b = self.expresion(Tipo::Booleano, p);
                    format!("({a} {operador} {b})")
                }
                2 => {
                    let operador = *self.azar.elegir(&["==", "!=", "<", "<=", ">", ">="]);
                    let a = self.expresion(Tipo::Texto, p);
                    let b = self.expresion(Tipo::Texto, p);
                    format!("({a} {operador} {b})")
                }
                _ => {
                    let operador = *self.azar.elegir(&["==", "!=", "<", "<=", ">", ">="]);
                    let a = self.numero(p);
                    let b = self.numero(p);
                    format!("({a} {operador} {b})")
                }
            },
            Tipo::ListaEntero | Tipo::ListaTexto => {
                let elemento = if tipo == Tipo::ListaEntero {
                    Tipo::Entero
                } else {
                    Tipo::Texto
                };
                match self.azar.hasta(5) {
                    0 => format!("{}.copiar()", self.expresion(tipo, p)),
                    3 => {
                        let variable = self.nombre_comun("c");
                        let fuente = *self.azar.elegir(&[Tipo::ListaEntero, Tipo::ListaTexto]);
                        let coleccion = self.expresion(fuente, p);
                        let tipo_variable = if fuente == Tipo::ListaEntero {
                            Tipo::Entero
                        } else {
                            Tipo::Texto
                        };
                        self.ambitos.push(Vec::new());
                        self.declarar(variable.clone(), tipo_variable, false);
                        let valor = self.expresion(elemento, p);
                        // Una condición puede dejar la lista vacía, así que se usa poco.
                        let condicion = if self.azar.probabilidad(20) {
                            format!(" si {}", self.expresion(Tipo::Booleano, p))
                        } else {
                            String::new()
                        };
                        self.ambitos.pop();
                        format!("[{valor} para {variable} en {coleccion}{condicion}]")
                    }
                    4 if tipo == Tipo::ListaTexto => {
                        format!("{}.claves()", self.expresion(Tipo::Diccionario, p))
                    }
                    1 if tipo == Tipo::ListaEntero => {
                        format!("{}.l", self.expresion(Tipo::Caja, p))
                    }
                    _ => {
                        let elementos: Vec<String> = (0..1 + self.azar.hasta(3))
                            .map(|_| self.expresion(elemento, p))
                            .collect();
                        format!("[{}]", elementos.join(", "))
                    }
                }
            }
            Tipo::Diccionario => {
                if self.azar.probabilidad(50) {
                    format!("{}.copiar()", self.expresion(Tipo::Diccionario, p))
                } else {
                    let clave = self.expresion(Tipo::Texto, p);
                    let valor = self.expresion(Tipo::Entero, p);
                    format!("{{{clave}: {valor}, \"fijo\": 1}}")
                }
            }
            Tipo::Par => {
                let a = self.expresion(Tipo::Entero, p);
                let b = self.expresion(Tipo::Texto, p);
                format!("({a}, {b})")
            }
            Tipo::OpcionEntero => format!("algo({})", self.expresion(Tipo::Entero, p)),
            Tipo::ResultadoEntero => {
                let funcion = *self.azar.elegir(&["mitad", "cuarto"]);
                format!("{funcion}({})", self.expresion(Tipo::Entero, p))
            }
            Tipo::Color => {
                if self.azar.probabilidad(30) {
                    "Color.Rojo".to_string()
                } else {
                    let a = self.expresion(Tipo::Entero, p);
                    let b = self.expresion(Tipo::Texto, p);
                    format!("Color.Mezcla({a}, {b})")
                }
            }
            Tipo::Caja => {
                let n = self.expresion(Tipo::Entero, p);
                let t = self.expresion(Tipo::Texto, p);
                let l = self.expresion(Tipo::ListaEntero, p);
                if self.azar.probabilidad(50) {
                    format!("Caja({n}, {t}, {l})")
                } else {
                    format!("Caja(l = {l}, t = {t}, n = {n})")
                }
            }
        }
    }

    /// El operando derecho de una operación. Si es una división, casi siempre es un literal
    /// distinto de cero: con divisores al azar la mitad de los programas acabarían en una
    /// división entre cero y el resto del programa nunca se ejecutaría.
    fn lado_derecho(&mut self, operador: &str, tipo: Tipo, profundidad: usize) -> String {
        if !es_division(operador) || self.azar.probabilidad(10) {
            return self.expresion(tipo, profundidad);
        }
        let opciones: &[&str] = match tipo {
            Tipo::Decimal => &["0.5", "1.5", "2.0", "-3.25", "7.0"],
            _ => &["1", "2", "3", "-4", "7", "10"],
        };
        self.azar.elegir(opciones).to_string()
    }

    fn numero(&mut self, profundidad: usize) -> String {
        let tipo = if self.azar.probabilidad(50) {
            Tipo::Entero
        } else {
            Tipo::Decimal
        };
        self.expresion(tipo, profundidad)
    }

    fn hoja(&mut self, tipo: Tipo) -> String {
        let constantes: Vec<String> = self
            .constantes
            .iter()
            .filter(|(_, t)| *t == tipo)
            .map(|(n, _)| n.clone())
            .collect();
        if !constantes.is_empty() && !self.ambitos.is_empty() && self.azar.probabilidad(20) {
            return self.azar.elegir(&constantes).clone();
        }
        let variables = self.visibles(tipo, false);
        if !variables.is_empty() && self.azar.probabilidad(60) {
            return self.azar.elegir(&variables).clone();
        }
        if self.extremos && self.azar.probabilidad(5) {
            match tipo {
                Tipo::Entero => return "9223372036854775807".to_string(),
                Tipo::Decimal => return "1e20".to_string(),
                _ => {}
            }
        }
        match tipo {
            Tipo::Entero => {
                let opciones = [
                    "0",
                    "1",
                    "2",
                    "3",
                    "7",
                    "10",
                    "42",
                    "1_000",
                    "9223372036854775807",
                ];
                self.azar.elegir(&opciones).to_string()
            }
            Tipo::Decimal => {
                let opciones = [
                    "0.0", "0.5", "1.5", "2.25", "3.0", "0.1", "1e3", "2.5e-3", "1e20",
                ];
                self.azar.elegir(&opciones).to_string()
            }
            Tipo::Texto => {
                let opciones = [
                    "\"\"",
                    "\"hola\"",
                    "\"ñandú\"",
                    "\"a b\"",
                    "\"{{x}}\"",
                    "\"Ü\"",
                ];
                self.azar.elegir(&opciones).to_string()
            }
            Tipo::Booleano => {
                let opciones = ["verdadero", "falso"];
                self.azar.elegir(&opciones).to_string()
            }
            Tipo::ListaEntero => {
                let opciones = ["[1]", "[3, -1, 2]", "[0, 0]"];
                self.azar.elegir(&opciones).to_string()
            }
            Tipo::ListaTexto => {
                let opciones = ["[\"b\", \"a\"]", "[\"ñandú\"]", "[\"it's\", \"\"]"];
                self.azar.elegir(&opciones).to_string()
            }
            Tipo::Caja => "Caja(1, \"caja\", [1])".to_string(),
            Tipo::OpcionEntero => "algo(1)".to_string(),
            Tipo::ResultadoEntero => "mitad(4)".to_string(),
            Tipo::Color => "Color.Rojo".to_string(),
            Tipo::Diccionario => "{\"a\": 1}".to_string(),
            Tipo::Par => "(1, \"uno\")".to_string(),
        }
    }

    /// Un texto con expresiones entre llaves. Dentro solo van variables y números, para no
    /// anidar comillas.
    fn texto_con_llaves(&mut self) -> String {
        let mut texto = String::from("\"");
        for _ in 0..1 + self.azar.hasta(3) {
            texto.push_str(self.azar.elegir(&["x=", " ", "é ", "{{", "}}", ""]));
            let tipo = *self.azar.elegir(&TIPOS);
            let variables = self.visibles(tipo, false);
            let dentro =
                if variables.is_empty() || tipo == Tipo::Texto && self.azar.probabilidad(50) {
                    let a = self.hoja(Tipo::Entero);
                    format!("{a} + 1")
                } else {
                    self.azar.elegir(&variables).clone()
                };
            // A veces con formato, como en Python.
            let formato = match tipo {
                Tipo::Entero if self.azar.probabilidad(40) => *self
                    .azar
                    .elegir(&[":,", ":>8", ":05d", ":+d", ":.2f", ":^7,", ":.1%"]),
                Tipo::Decimal if self.azar.probabilidad(40) => *self
                    .azar
                    .elegir(&[":.2f", ":10.3f", ":,.1f", ":.3e", ":.0%", ":<9", ":+.4f"]),
                Tipo::Texto if self.azar.probabilidad(30) => {
                    *self.azar.elegir(&[":>6", ":*^9", ":s"])
                }
                _ => "",
            };
            let formato = if dentro.ends_with("+ 1") { "" } else { formato };
            let _ = write!(texto, "{{{dentro}{formato}}}");
        }
        texto.push('"');
        texto
    }
}

fn es_division(operador: &str) -> bool {
    matches!(operador, "/" | "//" | "%")
}

#[test]
fn programas_al_azar_compilan_y_terminan() {
    let mut fallas = Vec::new();
    let semillas = comun::semillas("CULEBRA_ALEATORIOS", 10);
    let python = comun::python();
    let mut completos = 0;
    for &semilla in &semillas {
        let fuente = Generador::nuevo(semilla).programa();
        if std::env::var("CULEBRA_SEMILLA").is_ok() {
            eprintln!("--- programa de la semilla {semilla}\n{fuente}");
        }
        let mut reportar = |motivo: String| {
            let ruta = comun::guardar_caso(&format!("aleatorio-{semilla}.clb"), &fuente);
            fallas.push(format!(
                "semilla {semilla} ({}): {motivo}\nrepítelo con CULEBRA_SEMILLA={semilla}",
                ruta.display()
            ));
        };
        if let Err(error) = culebra::compilar_a_rust(&fuente, "aleatorio.clb") {
            reportar(format!(
                "Culebra rechazó un programa válido:\n{}",
                error.mostrar(&fuente, "aleatorio.clb")
            ));
            continue;
        }
        let nombre = format!("aleatorio_{semilla}.clb");
        let Some(salida) = comun::correr_culebra(&fuente, &nombre, Duration::from_secs(120)) else {
            reportar("no terminó a tiempo".to_string());
            continue;
        };
        let stderr = String::from_utf8_lossy(&salida.stderr);
        let error_de_ejecucion = stderr.starts_with("error al ejecutar el programa:");
        if salida.status.success() {
            completos += 1;
        } else if !error_de_ejecucion {
            reportar(format!("terminó mal ({}):\n{stderr}", salida.status));
            continue;
        }
        // La traducción a Python tiene que hacer exactamente lo mismo.
        if let Some(python) = &python {
            let Some(en_python) =
                comun::correr_en_python(python, &fuente, &nombre, Duration::from_secs(120))
            else {
                reportar("la versión en Python no terminó a tiempo".to_string());
                continue;
            };
            let (rust, python) = (
                comun::Resultado::de(&salida),
                comun::Resultado::de(&en_python),
            );
            if rust != python {
                reportar(format!(
                    "Rust y Python no coinciden:\n--- Rust\n{rust:#?}\n--- Python\n{python:#?}"
                ));
            }
        }
    }
    assert!(
        fallas.is_empty(),
        "{} programas fallaron:\n\n{}",
        fallas.len(),
        fallas.join("\n\n")
    );
    // Un error de ejecución es válido, pero si casi todos los programas acaban así, el
    // generador dejó de ejercitar el código que viene después del primer desborde.
    if semillas.len() >= 50 {
        assert!(
            completos * 4 >= semillas.len(),
            "solo {completos} de {} programas terminaron sin error de ejecución",
            semillas.len()
        );
    }
}

#[test]
fn programas_al_azar_se_formatean_sin_cambiar_su_significado() {
    // formatear revisa por dentro que los tokens no cambien; aquí, además, que formatear
    // dos veces dé lo mismo.
    for semilla in comun::semillas("CULEBRA_ALEATORIOS", 10)
        .into_iter()
        .chain(1000..1200)
    {
        let fuente = Generador::nuevo(semilla).programa();
        let una = culebra::formateador::formatear(&fuente).unwrap_or_else(|error| {
            panic!(
                "semilla {semilla}: {}",
                error.mostrar(&fuente, "aleatorio.clb")
            )
        });
        let dos = culebra::formateador::formatear(&una).unwrap();
        assert_eq!(
            una, dos,
            "semilla {semilla}: formatear otra vez cambió el programa"
        );
    }
}
