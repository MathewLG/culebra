//! Análisis sintáctico: convierte los tokens en el árbol del programa.
//!
//! ```text
//! programa   = { función }
//! función    = "función" NOMBRE "(" [ parámetro { "," parámetro } ] ")" [ "->" TIPO ] ":" bloque
//! parámetro  = NOMBRE ":" TIPO
//! bloque     = NuevaLinea Indentar { sentencia } Desindentar
//! sentencia  = "si" expresión ":" bloque { "sino" "si" expresión ":" bloque } [ "sino" ":" bloque ]
//!            | "mientras" expresión ":" bloque
//!            | "para" NOMBRE "en" expresión ":" bloque
//!            | "regresa" [ expresión ] NuevaLinea
//!            | "romper" NuevaLinea | "continuar" NuevaLinea
//!            | NOMBRE ( "=" | "+=" | "-=" | "*=" | "/=" ) expresión NuevaLinea
//!            | expresión NuevaLinea
//! ```
//!
//! Las expresiones siguen esta precedencia, de menor a mayor: `o`, `y`, `no`, comparaciones,
//! `+ -`, `* / // %`, el signo `-` y por último los valores, llamadas y paréntesis.

use crate::ast::{
    Expresion, Funcion, OperadorBinario, OperadorUnario, Parametro, ParteTexto, Programa,
    Sentencia, TipoEscrito,
};
use crate::error::{Error, Posicion};
use crate::lexico::{self, Tipo, Token};

pub fn analizar(tokens: &[Token]) -> Result<Programa, Error> {
    let mut analizador = Analizador { tokens, actual: 0 };
    analizador.programa()
}

struct Analizador<'a> {
    tokens: &'a [Token],
    actual: usize,
}

impl Analizador<'_> {
    fn programa(&mut self) -> Result<Programa, Error> {
        let mut funciones = Vec::new();
        loop {
            match self.ver().tipo {
                Tipo::Fin => break,
                Tipo::NuevaLinea => self.avanzar(),
                Tipo::Funcion => funciones.push(self.funcion()?),
                _ => {
                    return Err(Error::nuevo(
                        format!("esperaba una función y encontré {}", describir(&self.ver().tipo)),
                        self.ver().posicion,
                    )
                    .con_ayuda("todo el código vive dentro de funciones; el programa empieza en función principal():"));
                }
            }
        }
        Ok(Programa { funciones })
    }

    fn funcion(&mut self) -> Result<Funcion, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Funcion, "la palabra función")?;
        let nombre = self.nombre("el nombre de la función")?;
        self.esperar(Tipo::ParenIzq, "'(' después del nombre de la función")?;
        let mut parametros = Vec::new();
        if self.ver().tipo != Tipo::ParenDer {
            parametros.push(self.parametro()?);
            while self.ver().tipo == Tipo::Coma {
                self.avanzar();
                parametros.push(self.parametro()?);
            }
        }
        self.esperar(Tipo::ParenDer, "')' para cerrar los parámetros")?;
        let retorno = if self.ver().tipo == Tipo::Flecha {
            self.avanzar();
            Some(self.tipo_escrito()?)
        } else {
            None
        };
        self.esperar(Tipo::DosPuntos, "':' al final de la línea de la función")?;
        let cuerpo = self.bloque("la función")?;
        Ok(Funcion {
            nombre,
            parametros,
            retorno,
            cuerpo,
            posicion,
        })
    }

    fn parametro(&mut self) -> Result<Parametro, Error> {
        let posicion = self.ver().posicion;
        let nombre = self.nombre("el nombre del parámetro")?;
        if self.ver().tipo != Tipo::DosPuntos {
            return Err(Error::nuevo(
                format!("al parámetro '{nombre}' le falta su tipo"),
                self.ver().posicion,
            )
            .con_ayuda(format!(
                "escribe su tipo después de dos puntos, por ejemplo {nombre}: Entero"
            )));
        }
        self.avanzar();
        let tipo = self.tipo_escrito()?;
        Ok(Parametro {
            nombre,
            tipo,
            posicion,
        })
    }

    fn tipo_escrito(&mut self) -> Result<TipoEscrito, Error> {
        let posicion = self.ver().posicion;
        let nombre = self.nombre("un tipo, como Entero o Texto")?;
        Ok(TipoEscrito { nombre, posicion })
    }

    fn bloque(&mut self, de_que: &str) -> Result<Vec<Sentencia>, Error> {
        self.esperar(Tipo::NuevaLinea, "un salto de línea después de ':'")?;
        if self.ver().tipo != Tipo::Indentar {
            return Err(
                Error::nuevo(format!("{de_que} no tiene cuerpo"), self.ver().posicion).con_ayuda(
                    "escribe el cuerpo en las líneas siguientes, con 4 espacios más de sangría",
                ),
            );
        }
        self.avanzar();
        let mut sentencias = Vec::new();
        while !matches!(self.ver().tipo, Tipo::Desindentar | Tipo::Fin) {
            sentencias.push(self.sentencia()?);
        }
        self.esperar(Tipo::Desindentar, "el fin del bloque")?;
        Ok(sentencias)
    }

    fn sentencia(&mut self) -> Result<Sentencia, Error> {
        let posicion = self.ver().posicion;
        let asigna_despues = matches!(
            self.ver_siguiente().tipo,
            Tipo::Asignar
                | Tipo::MasIgual
                | Tipo::MenosIgual
                | Tipo::PorIgual
                | Tipo::EntreIgual
                | Tipo::EntreEnteroIgual
                | Tipo::ResiduoIgual
        );
        if palabra_reservada(&self.ver().tipo) && asigna_despues {
            return Err(Error::nuevo(
                format!(
                    "no puedes usar {} como nombre de variable",
                    describir(&self.ver().tipo)
                ),
                posicion,
            )
            .con_ayuda("esa palabra está reservada por Culebra; usa otro nombre"));
        }
        match self.ver().tipo.clone() {
            Tipo::Si => self.si(),
            Tipo::Sino => Err(Error::nuevo("este sino no tiene un si antes", posicion)
                .con_ayuda("el sino va justo después del bloque de un si, con la misma sangría")),
            Tipo::Mientras => {
                self.avanzar();
                let condicion = self.condicion()?;
                self.esperar(Tipo::DosPuntos, "':' al final del mientras")?;
                let cuerpo = self.bloque("el mientras")?;
                Ok(Sentencia::Mientras {
                    condicion,
                    cuerpo,
                    posicion,
                })
            }
            Tipo::Para => {
                self.avanzar();
                let variable = self.nombre("el nombre de la variable del para")?;
                self.esperar(Tipo::En, "la palabra en, como en: para i en rango(10)")?;
                let iterable = self.expresion()?;
                self.esperar(Tipo::DosPuntos, "':' al final del para")?;
                let cuerpo = self.bloque("el para")?;
                Ok(Sentencia::Para {
                    variable,
                    iterable,
                    cuerpo,
                    posicion,
                })
            }
            Tipo::Regresa => {
                self.avanzar();
                let valor = if self.ver().tipo == Tipo::NuevaLinea {
                    None
                } else {
                    Some(self.expresion()?)
                };
                self.fin_de_linea()?;
                Ok(Sentencia::Regresa { valor, posicion })
            }
            Tipo::Romper => {
                self.avanzar();
                self.fin_de_linea()?;
                Ok(Sentencia::Romper(posicion))
            }
            Tipo::Continuar => {
                self.avanzar();
                self.fin_de_linea()?;
                Ok(Sentencia::Continuar(posicion))
            }
            Tipo::Identificador(nombre) => {
                let operador = match self.ver_siguiente().tipo {
                    Tipo::Asignar => Some(None),
                    Tipo::MasIgual => Some(Some(OperadorBinario::Suma)),
                    Tipo::MenosIgual => Some(Some(OperadorBinario::Resta)),
                    Tipo::PorIgual => Some(Some(OperadorBinario::Multiplicacion)),
                    Tipo::EntreIgual => Some(Some(OperadorBinario::Division)),
                    Tipo::EntreEnteroIgual => Some(Some(OperadorBinario::DivisionEntera)),
                    Tipo::ResiduoIgual => Some(Some(OperadorBinario::Residuo)),
                    _ => None,
                };
                if let Some(operador) = operador {
                    self.avanzar();
                    self.avanzar();
                    let valor = self.expresion()?;
                    self.fin_de_linea()?;
                    return Ok(Sentencia::Asignacion {
                        nombre,
                        operador,
                        valor,
                        posicion,
                    });
                }
                let expresion = self.expresion()?;
                self.fin_de_linea()?;
                Ok(Sentencia::Expresion(expresion))
            }
            _ => {
                let expresion = self.expresion()?;
                self.fin_de_linea()?;
                Ok(Sentencia::Expresion(expresion))
            }
        }
    }

    fn si(&mut self) -> Result<Sentencia, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Si, "la palabra si")?;
        let condicion = self.condicion()?;
        self.esperar(Tipo::DosPuntos, "':' al final del si")?;
        let mut ramas = vec![(condicion, self.bloque("el si")?)];
        let mut sino = None;
        while self.ver().tipo == Tipo::Sino {
            self.avanzar();
            if self.ver().tipo == Tipo::Si {
                self.avanzar();
                let condicion = self.condicion()?;
                self.esperar(Tipo::DosPuntos, "':' al final del sino si")?;
                ramas.push((condicion, self.bloque("el sino si")?));
            } else {
                self.esperar(Tipo::DosPuntos, "':' después de sino")?;
                sino = Some(self.bloque("el sino")?);
                break;
            }
        }
        Ok(Sentencia::Si {
            ramas,
            sino,
            posicion,
        })
    }

    /// La condición de un `si` o `mientras`. Detecta el error común de escribir `=` en
    /// lugar de `==`.
    fn condicion(&mut self) -> Result<Expresion, Error> {
        let expresion = self.expresion()?;
        if self.ver().tipo == Tipo::Asignar {
            return Err(
                Error::nuevo("una condición no puede asignar", self.ver().posicion)
                    .con_ayuda("para comparar usa ==, no ="),
            );
        }
        Ok(expresion)
    }

    fn expresion(&mut self) -> Result<Expresion, Error> {
        self.o()
    }

    fn o(&mut self) -> Result<Expresion, Error> {
        let mut izquierda = self.y()?;
        while self.ver().tipo == Tipo::O {
            let posicion = self.ver().posicion;
            self.avanzar();
            let derecha = self.y()?;
            izquierda = binaria(OperadorBinario::O, izquierda, derecha, posicion);
        }
        Ok(izquierda)
    }

    fn y(&mut self) -> Result<Expresion, Error> {
        let mut izquierda = self.no()?;
        while self.ver().tipo == Tipo::Y {
            let posicion = self.ver().posicion;
            self.avanzar();
            let derecha = self.no()?;
            izquierda = binaria(OperadorBinario::Y, izquierda, derecha, posicion);
        }
        Ok(izquierda)
    }

    fn no(&mut self) -> Result<Expresion, Error> {
        if self.ver().tipo == Tipo::No {
            let posicion = self.ver().posicion;
            self.avanzar();
            let operando = self.no()?;
            return Ok(Expresion::Unaria {
                operador: OperadorUnario::No,
                operando: Box::new(operando),
                posicion,
            });
        }
        self.comparacion()
    }

    fn comparacion(&mut self) -> Result<Expresion, Error> {
        let izquierda = self.suma()?;
        let Some(operador) = operador_comparacion(&self.ver().tipo) else {
            return Ok(izquierda);
        };
        let posicion = self.ver().posicion;
        self.avanzar();
        let derecha = self.suma()?;
        if operador_comparacion(&self.ver().tipo).is_some() {
            return Err(
                Error::nuevo("no se pueden encadenar comparaciones", self.ver().posicion)
                    .con_ayuda("únelas con y, por ejemplo: a < b y b < c"),
            );
        }
        Ok(binaria(operador, izquierda, derecha, posicion))
    }

    fn suma(&mut self) -> Result<Expresion, Error> {
        let mut izquierda = self.producto()?;
        loop {
            let operador = match self.ver().tipo {
                Tipo::Mas => OperadorBinario::Suma,
                Tipo::Menos => OperadorBinario::Resta,
                _ => return Ok(izquierda),
            };
            let posicion = self.ver().posicion;
            self.avanzar();
            let derecha = self.producto()?;
            izquierda = binaria(operador, izquierda, derecha, posicion);
        }
    }

    fn producto(&mut self) -> Result<Expresion, Error> {
        let mut izquierda = self.signo()?;
        loop {
            let operador = match self.ver().tipo {
                Tipo::Por => OperadorBinario::Multiplicacion,
                Tipo::Entre => OperadorBinario::Division,
                Tipo::EntreEntero => OperadorBinario::DivisionEntera,
                Tipo::Residuo => OperadorBinario::Residuo,
                _ => return Ok(izquierda),
            };
            let posicion = self.ver().posicion;
            self.avanzar();
            let derecha = self.signo()?;
            izquierda = binaria(operador, izquierda, derecha, posicion);
        }
    }

    fn signo(&mut self) -> Result<Expresion, Error> {
        if self.ver().tipo == Tipo::Menos {
            let posicion = self.ver().posicion;
            self.avanzar();
            let operando = self.signo()?;
            return Ok(Expresion::Unaria {
                operador: OperadorUnario::Negativo,
                operando: Box::new(operando),
                posicion,
            });
        }
        self.primario()
    }

    fn primario(&mut self) -> Result<Expresion, Error> {
        let token = self.ver().clone();
        let posicion = token.posicion;
        match token.tipo {
            Tipo::Entero(valor) => {
                self.avanzar();
                Ok(Expresion::Entero { valor, posicion })
            }
            Tipo::Decimal(valor) => {
                self.avanzar();
                Ok(Expresion::Decimal { valor, posicion })
            }
            Tipo::Verdadero | Tipo::Falso => {
                self.avanzar();
                Ok(Expresion::Booleano {
                    valor: token.tipo == Tipo::Verdadero,
                    posicion,
                })
            }
            Tipo::Texto(partes) => {
                self.avanzar();
                let partes = partes
                    .into_iter()
                    .map(|parte| match parte {
                        lexico::ParteTexto::Literal(texto) => Ok(ParteTexto::Literal(texto)),
                        lexico::ParteTexto::Expresion { fuente, posicion } => {
                            expresion_incrustada(&fuente, posicion).map(ParteTexto::Expresion)
                        }
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Expresion::Texto { partes, posicion })
            }
            Tipo::Identificador(nombre) => {
                self.avanzar();
                if self.ver().tipo != Tipo::ParenIzq {
                    return Ok(Expresion::Variable { nombre, posicion });
                }
                self.avanzar();
                let mut argumentos = Vec::new();
                if self.ver().tipo != Tipo::ParenDer {
                    argumentos.push(self.expresion()?);
                    while self.ver().tipo == Tipo::Coma {
                        self.avanzar();
                        argumentos.push(self.expresion()?);
                    }
                }
                self.esperar(Tipo::ParenDer, "')' para cerrar la llamada")?;
                Ok(Expresion::Llamada {
                    nombre,
                    argumentos,
                    posicion,
                })
            }
            Tipo::ParenIzq => {
                self.avanzar();
                let expresion = self.expresion()?;
                self.esperar(Tipo::ParenDer, "')' para cerrar el paréntesis")?;
                Ok(expresion)
            }
            otro => Err(Error::nuevo(
                format!("esperaba un valor y encontré {}", describir(&otro)),
                posicion,
            )),
        }
    }

    fn nombre(&mut self, que: &str) -> Result<String, Error> {
        let token = self.ver().clone();
        if let Tipo::Identificador(nombre) = token.tipo {
            self.avanzar();
            Ok(nombre)
        } else {
            let mut error = Error::nuevo(
                format!("esperaba {que} y encontré {}", describir(&token.tipo)),
                token.posicion,
            );
            if palabra_reservada(&token.tipo) {
                error = error.con_ayuda("esa palabra está reservada por Culebra; usa otro nombre");
            }
            Err(error)
        }
    }

    fn fin_de_linea(&mut self) -> Result<(), Error> {
        if self.ver().tipo == Tipo::Asignar {
            return Err(
                Error::nuevo("aquí no se puede asignar", self.ver().posicion).con_ayuda(
                    "solo se asigna a una variable: nombre = valor; para comparar usa ==",
                ),
            );
        }
        self.esperar(Tipo::NuevaLinea, "el fin de la línea")
    }

    fn esperar(&mut self, tipo: Tipo, que: &str) -> Result<(), Error> {
        if self.ver().tipo == tipo {
            self.avanzar();
            Ok(())
        } else {
            Err(Error::nuevo(
                format!("esperaba {que} y encontré {}", describir(&self.ver().tipo)),
                self.ver().posicion,
            ))
        }
    }

    fn ver(&self) -> &Token {
        // El análisis léxico siempre termina con `Fin`, así que el último token existe.
        &self.tokens[self.actual.min(self.tokens.len() - 1)]
    }

    fn ver_siguiente(&self) -> &Token {
        &self.tokens[(self.actual + 1).min(self.tokens.len() - 1)]
    }

    fn avanzar(&mut self) {
        if self.actual < self.tokens.len() - 1 {
            self.actual += 1;
        }
    }
}

/// Lee la expresión que va entre llaves dentro de un texto.
fn expresion_incrustada(fuente: &str, posicion: Posicion) -> Result<Expresion, Error> {
    let tokens = lexico::analizar_fragmento(fuente, posicion)?;
    let mut analizador = Analizador {
        tokens: &tokens,
        actual: 0,
    };
    let expresion = analizador.expresion()?;
    if analizador.ver().tipo != Tipo::Fin {
        return Err(Error::nuevo(
            format!(
                "sobra {} dentro de las llaves",
                describir(&analizador.ver().tipo)
            ),
            analizador.ver().posicion,
        ));
    }
    Ok(expresion)
}

fn binaria(
    operador: OperadorBinario,
    izquierda: Expresion,
    derecha: Expresion,
    posicion: Posicion,
) -> Expresion {
    Expresion::Binaria {
        operador,
        izquierda: Box::new(izquierda),
        derecha: Box::new(derecha),
        posicion,
    }
}

fn operador_comparacion(tipo: &Tipo) -> Option<OperadorBinario> {
    Some(match tipo {
        Tipo::Igual => OperadorBinario::Igual,
        Tipo::Distinto => OperadorBinario::Distinto,
        Tipo::Menor => OperadorBinario::Menor,
        Tipo::MenorIgual => OperadorBinario::MenorIgual,
        Tipo::Mayor => OperadorBinario::Mayor,
        Tipo::MayorIgual => OperadorBinario::MayorIgual,
        _ => return None,
    })
}

fn palabra_reservada(tipo: &Tipo) -> bool {
    matches!(
        tipo,
        Tipo::Funcion
            | Tipo::Regresa
            | Tipo::Si
            | Tipo::Sino
            | Tipo::Mientras
            | Tipo::Para
            | Tipo::En
            | Tipo::Romper
            | Tipo::Continuar
            | Tipo::Verdadero
            | Tipo::Falso
            | Tipo::Y
            | Tipo::O
            | Tipo::No
    )
}

fn describir(tipo: &Tipo) -> String {
    let fijo = match tipo {
        Tipo::Identificador(nombre) => return format!("el nombre '{nombre}'"),
        Tipo::Entero(valor) => return format!("el número {valor}"),
        Tipo::Decimal(valor) => return format!("el número {valor}"),
        Tipo::Funcion => "la palabra función",
        Tipo::Regresa => "la palabra regresa",
        Tipo::Si => "la palabra si",
        Tipo::Sino => "la palabra sino",
        Tipo::Mientras => "la palabra mientras",
        Tipo::Para => "la palabra para",
        Tipo::En => "la palabra en",
        Tipo::Romper => "la palabra romper",
        Tipo::Continuar => "la palabra continuar",
        Tipo::Verdadero => "la palabra verdadero",
        Tipo::Falso => "la palabra falso",
        Tipo::Y => "la palabra y",
        Tipo::O => "la palabra o",
        Tipo::No => "la palabra no",
        Tipo::Texto(_) => "un texto",
        Tipo::ParenIzq => "'('",
        Tipo::ParenDer => "')'",
        Tipo::DosPuntos => "':'",
        Tipo::Coma => "','",
        Tipo::Flecha => "'->'",
        Tipo::Asignar => "'='",
        Tipo::MasIgual => "'+='",
        Tipo::MenosIgual => "'-='",
        Tipo::PorIgual => "'*='",
        Tipo::EntreIgual => "'/='",
        Tipo::EntreEnteroIgual => "'//='",
        Tipo::ResiduoIgual => "'%='",
        Tipo::Mas => "'+'",
        Tipo::Menos => "'-'",
        Tipo::Por => "'*'",
        Tipo::Entre => "'/'",
        Tipo::EntreEntero => "'//'",
        Tipo::Residuo => "'%'",
        Tipo::Igual => "'=='",
        Tipo::Distinto => "'!='",
        Tipo::Menor => "'<'",
        Tipo::MenorIgual => "'<='",
        Tipo::Mayor => "'>'",
        Tipo::MayorIgual => "'>='",
        Tipo::NuevaLinea => "el fin de la línea",
        Tipo::Indentar => "una sangría de más",
        Tipo::Desindentar => "el fin del bloque",
        Tipo::Fin => "el fin del archivo",
    };
    fijo.to_string()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn programa(fuente: &str) -> Result<Programa, Error> {
        analizar(&lexico::analizar(fuente)?)
    }

    fn cuerpo(fuente_cuerpo: &str) -> Vec<Sentencia> {
        let fuente = format!("función principal():\n{fuente_cuerpo}");
        programa(&fuente).unwrap().funciones.remove(0).cuerpo
    }

    fn expresion(texto: &str) -> Expresion {
        match cuerpo(&format!("    x = {texto}\n")).remove(0) {
            Sentencia::Asignacion { valor, .. } => valor,
            otra => panic!("esperaba una asignación: {otra:?}"),
        }
    }

    /// Muestra una expresión con paréntesis explícitos para revisar la precedencia.
    fn forma(e: &Expresion) -> String {
        match e {
            Expresion::Entero { valor, .. } => valor.to_string(),
            Expresion::Variable { nombre, .. } => nombre.clone(),
            Expresion::Booleano { valor, .. } => valor.to_string(),
            Expresion::Binaria {
                operador,
                izquierda,
                derecha,
                ..
            } => {
                format!(
                    "({} {} {})",
                    forma(izquierda),
                    operador.simbolo(),
                    forma(derecha)
                )
            }
            Expresion::Unaria {
                operador: OperadorUnario::Negativo,
                operando,
                ..
            } => {
                format!("(-{})", forma(operando))
            }
            Expresion::Unaria {
                operador: OperadorUnario::No,
                operando,
                ..
            } => {
                format!("(no {})", forma(operando))
            }
            Expresion::Llamada {
                nombre, argumentos, ..
            } => {
                let argumentos: Vec<_> = argumentos.iter().map(forma).collect();
                format!("{nombre}({})", argumentos.join(", "))
            }
            otra => format!("{otra:?}"),
        }
    }

    #[test]
    fn precedencia_aritmetica() {
        assert_eq!(forma(&expresion("1 + 2 * 3 - 4")), "((1 + (2 * 3)) - 4)");
        assert_eq!(forma(&expresion("-a // b % c")), "(((-a) // b) % c)");
        assert_eq!(forma(&expresion("(1 + 2) * 3")), "((1 + 2) * 3)");
    }

    #[test]
    fn precedencia_logica() {
        assert_eq!(
            forma(&expresion("no a < b y c o d == 1")),
            "(((no (a < b)) y c) o (d == 1))"
        );
    }

    #[test]
    fn llamadas_con_argumentos() {
        assert_eq!(
            forma(&expresion("suma(1, f(2) * 3)")),
            "suma(1, (f(2) * 3))"
        );
    }

    #[test]
    fn funcion_con_parametros_y_retorno() {
        let p =
            programa("función suma(a: Entero, b: Entero) -> Entero:\n    regresa a + b\n").unwrap();
        let f = &p.funciones[0];
        assert_eq!(f.parametros.len(), 2);
        assert_eq!(f.parametros[1].tipo.nombre, "Entero");
        assert_eq!(f.retorno.as_ref().unwrap().nombre, "Entero");
    }

    #[test]
    fn si_con_sino_si_y_sino() {
        let sentencias =
            cuerpo("    si a:\n        f()\n    sino si b:\n        g()\n    sino:\n        h()\n");
        let Sentencia::Si { ramas, sino, .. } = &sentencias[0] else {
            panic!("debería ser un si");
        };
        assert_eq!(ramas.len(), 2);
        assert!(sino.is_some());
    }

    #[test]
    fn para_y_mientras() {
        let sentencias = cuerpo(
            "    para i en rango(3):\n        romper\n    mientras verdadero:\n        continuar\n",
        );
        assert!(matches!(&sentencias[0], Sentencia::Para { variable, .. } if variable == "i"));
        assert!(matches!(&sentencias[1], Sentencia::Mientras { .. }));
    }

    #[test]
    fn asignacion_compuesta() {
        let sentencias = cuerpo("    total += 5\n");
        assert!(matches!(
            &sentencias[0],
            Sentencia::Asignacion {
                operador: Some(OperadorBinario::Suma),
                ..
            }
        ));
    }

    #[test]
    fn expresion_dentro_de_un_texto() {
        let Expresion::Texto { partes, .. } = expresion("\"total: {a + 1}\"") else {
            panic!("debería ser un texto");
        };
        let ParteTexto::Expresion(dentro) = &partes[1] else {
            panic!("la segunda parte debería ser una expresión");
        };
        assert_eq!(forma(dentro), "(a + 1)");
        // La posición de una operación es la de su operador: el `+`.
        assert_eq!(
            dentro.posicion(),
            Posicion {
                linea: 2,
                columna: 20
            }
        );
    }

    #[test]
    fn codigo_fuera_de_una_funcion() {
        let error = programa("imprimir(\"hola\")\n").unwrap_err();
        assert_eq!(
            error.mensaje,
            "esperaba una función y encontré el nombre 'imprimir'"
        );
    }

    #[test]
    fn falta_dos_puntos() {
        let error = programa("función principal()\n    imprimir(\"hola\")\n").unwrap_err();
        assert_eq!(
            error.mensaje,
            "esperaba ':' al final de la línea de la función y encontré el fin de la línea"
        );
    }

    #[test]
    fn funcion_sin_cuerpo() {
        let error = programa("función principal():\n").unwrap_err();
        assert_eq!(error.mensaje, "la función no tiene cuerpo");
    }

    #[test]
    fn parametro_sin_tipo() {
        let error = programa("función f(a):\n    regresa\n").unwrap_err();
        assert_eq!(error.mensaje, "al parámetro 'a' le falta su tipo");
    }

    #[test]
    fn asignacion_en_una_condicion() {
        let error = programa("función principal():\n    si x = 1:\n        f()\n").unwrap_err();
        assert_eq!(error.mensaje, "una condición no puede asignar");
    }

    #[test]
    fn comparaciones_encadenadas() {
        let error = programa("función principal():\n    x = a < b < c\n").unwrap_err();
        assert_eq!(error.mensaje, "no se pueden encadenar comparaciones");
    }

    #[test]
    fn sino_suelto() {
        let error = programa("función principal():\n    sino:\n        f()\n").unwrap_err();
        assert_eq!(error.mensaje, "este sino no tiene un si antes");
    }

    #[test]
    fn palabra_reservada_como_nombre() {
        let error = programa("función si():\n    regresa\n").unwrap_err();
        assert_eq!(
            error.ayuda.as_deref(),
            Some("esa palabra está reservada por Culebra; usa otro nombre")
        );
    }
}
