//! Análisis sintáctico: convierte los tokens en el árbol del programa.
//!
//! ```text
//! programa   = { "usar" NOMBRE { "::" NOMBRE } | "importar" NOMBRE | constante
//!              | función | estructura | enumeración }
//! constante  = NOMBRE "=" expresión NuevaLinea
//! estructura = "estructura" NOMBRE ":" NuevaLinea Indentar { NOMBRE ":" TIPO NuevaLinea | método } Desindentar
//! método     = "función" NOMBRE "(" "yo" { "," parámetro } ")" [ "->" TIPO ] ":" bloque
//! enumeración = "enumeración" NOMBRE ":" NuevaLinea Indentar { variante NuevaLinea } Desindentar
//! variante   = NOMBRE [ "(" parámetro { "," parámetro } ")" ]
//! función    = "función" NOMBRE "(" [ parámetro { "," parámetro } ] ")" [ "->" TIPO ] ":" bloque
//! parámetro  = NOMBRE ":" TIPO
//! TIPO       = NOMBRE [ "." NOMBRE ] [ "[" TIPO { "," TIPO } "]" ]
//! bloque     = NuevaLinea Indentar { sentencia } Desindentar
//! sentencia  = "si" expresión ":" bloque { "sino" "si" expresión ":" bloque } [ "sino" ":" bloque ]
//!            | "mientras" expresión ":" bloque
//!            | "para" NOMBRE { "," NOMBRE } "en" expresión ":" bloque
//!            | "regresa" [ tupla ] NuevaLinea
//!            | "romper" NuevaLinea | "continuar" NuevaLinea
//!            | "coincidir" expresión ":" NuevaLinea Indentar { "caso" patrón ":" bloque } Desindentar
//!            | NOMBRE ":" TIPO "=" tupla NuevaLinea
//!            | NOMBRE "," NOMBRE { "," NOMBRE } "=" tupla NuevaLinea
//!            | destino ( "=" | "+=" | "-=" | "*=" | "/=" | "//=" | "%=" ) tupla NuevaLinea
//!            | expresión NuevaLinea
//! tupla      = expresión { "," expresión }
//! destino    = NOMBRE | expresión "[" expresión "]" | expresión "." NOMBRE
//! patrón     = "_" | "nada" | literal | NOMBRE [ "." NOMBRE ] [ "(" enlace { "," enlace } ")" ]
//! valores    = "[" [ expresión { "," expresión } ] "]"
//!            | "[" expresión "para" NOMBRE [ "," NOMBRE ] "en" expresión [ "si" expresión ] "]"
//!            | "{" [ expresión ":" expresión { "," expresión ":" expresión } ] "}"
//!            | "(" expresión "," [ expresión { "," expresión } ] ")"
//!            | NOMBRE "=>" expresión
//!            | "(" [ NOMBRE { "," NOMBRE } ] ")" "=>" expresión
//! ```
//!
//! La especificación completa, con ejemplos que se prueban, está en `docs/especificacion.md`.
//!
//! Las expresiones siguen esta precedencia, de menor a mayor: `o`, `y`, `no`, comparaciones
//! (incluidas `en` y `no en`), `+ -`, `* / // %`, el signo `-`, `**`, y por último los valores con
//! sus sufijos: llamadas, `.campo`, `.método(...)`, índices `[i]` y `?`.

use crate::ast::{
    Argumento, Caso, Constante, Destino, Enumeracion, Estructura, Expresion, FirmaExterna, Funcion,
    OperadorBinario, OperadorUnario, Parametro, ParteTexto, Patron, Programa, Sentencia,
    TipoEscrito, Uso, Variante,
};
use crate::error::{Error, Posicion};
use crate::lexico::{self, Tipo, Token};
use crate::sugerencias;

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
        let mut estructuras = Vec::new();
        let mut enumeraciones = Vec::new();
        let mut usos = Vec::new();
        let mut importaciones = Vec::new();
        let mut constantes = Vec::new();
        loop {
            match self.ver().tipo {
                Tipo::Fin => break,
                Tipo::NuevaLinea => self.avanzar(),
                // `importar` no es palabra reservada: solo cuenta al principio de una línea
                // de nivel superior, seguida de un nombre.
                Tipo::Identificador(ref palabra)
                    if palabra == "importar"
                        && matches!(self.ver_siguiente().tipo, Tipo::Identificador(_)) =>
                {
                    self.avanzar();
                    let posicion = self.ver().posicion;
                    let modulo = self.nombre("el nombre del módulo")?;
                    self.esperar(Tipo::NuevaLinea, "el fin de la línea de importar")?;
                    importaciones.push((modulo, posicion));
                }
                Tipo::Funcion => funciones.push(self.funcion()?),
                Tipo::Estructura => {
                    let (estructura, metodos) = self.estructura()?;
                    estructuras.push(estructura);
                    funciones.extend(metodos);
                }
                Tipo::Identificador(_) if self.ver_siguiente().tipo == Tipo::Asignar => {
                    let posicion = self.ver().posicion;
                    let nombre = self.nombre("el nombre de la constante")?;
                    self.avanzar();
                    let valor = self.expresion()?;
                    self.esperar(Tipo::NuevaLinea, "el fin de la línea de la constante")?;
                    constantes.push(Constante {
                        nombre,
                        valor,
                        posicion,
                    });
                }
                Tipo::Identificador(ref nombre)
                    if palabra_de_python(nombre).is_some()
                        && matches!(self.ver_siguiente().tipo, Tipo::Identificador(_)) =>
                {
                    return Err(self.palabra_de_python(nombre));
                }
                Tipo::Enumeracion => enumeraciones.push(self.enumeracion()?),
                Tipo::Usar => {
                    let posicion = self.ver().posicion;
                    self.avanzar();
                    let mut ruta = vec![self.nombre("el nombre de un módulo, como es::archivo")?];
                    while self.ver().tipo == Tipo::DobleDosPuntos {
                        self.avanzar();
                        ruta.push(self.nombre("el nombre de un módulo después de ::")?);
                    }
                    let version = match &self.ver().tipo {
                        Tipo::Texto(partes) => match partes.as_slice() {
                            [crate::lexico::ParteTexto::Literal(version)] => {
                                let version = version.clone();
                                self.avanzar();
                                Some(version)
                            }
                            _ => {
                                return Err(Error::nuevo(
                                    "la versión de un crate no puede llevar expresiones entre llaves",
                                    self.ver().posicion,
                                ));
                            }
                        },
                        _ => None,
                    };
                    self.esperar(Tipo::NuevaLinea, "el fin de la línea de usar")?;
                    let mut funciones = Vec::new();
                    if self.ver().tipo == Tipo::Indentar {
                        self.avanzar();
                        while !matches!(self.ver().tipo, Tipo::Desindentar | Tipo::Fin) {
                            if self.ver().tipo == Tipo::NuevaLinea {
                                self.avanzar();
                                continue;
                            }
                            let posicion = self.ver().posicion;
                            self.esperar(
                                Tipo::Funcion,
                                "la firma de una función del crate, como función nombre(x: Texto) -> Entero",
                            )?;
                            let (nombre, parametros, retorno) = self.firma()?;
                            self.esperar(Tipo::NuevaLinea, "el fin de la firma")?;
                            funciones.push(FirmaExterna {
                                nombre,
                                parametros,
                                retorno,
                                posicion,
                            });
                        }
                        if self.ver().tipo == Tipo::Desindentar {
                            self.avanzar();
                        }
                    }
                    usos.push(Uso {
                        ruta,
                        version,
                        funciones,
                        posicion,
                    });
                }
                _ => {
                    return Err(Error::nuevo(
                        format!("esperaba una función y encontré {}", describir(&self.ver().tipo)),
                        self.ver().posicion,
                    )
                    .con_ayuda("todo el código vive dentro de funciones; el programa empieza en función principal():"));
                }
            }
        }
        Ok(Programa {
            importaciones,
            modulos: Vec::new(),
            archivos: Vec::new(),
            usos,
            estructuras,
            enumeraciones,
            funciones,
            constantes,
        })
    }

    fn enumeracion(&mut self) -> Result<Enumeracion, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Enumeracion, "la palabra enumeración")?;
        let nombre = self.nombre("el nombre de la enumeración")?;
        self.esperar(Tipo::DosPuntos, "':' después del nombre de la enumeración")?;
        self.esperar(Tipo::NuevaLinea, "un salto de línea después de ':'")?;
        if self.ver().tipo != Tipo::Indentar {
            return Err(Error::nuevo(
                format!("la enumeración '{nombre}' no tiene variantes"),
                self.ver().posicion,
            )
            .con_ayuda(
                "escribe cada variante en su propia línea, con sangría: Circulo(radio: Decimal)",
            ));
        }
        self.avanzar();
        let mut variantes = Vec::new();
        while !matches!(self.ver().tipo, Tipo::Desindentar | Tipo::Fin) {
            let posicion = self.ver().posicion;
            let nombre = self.nombre("el nombre de una variante")?;
            let mut campos = Vec::new();
            if self.ver().tipo == Tipo::ParenIzq {
                self.avanzar();
                while self.ver().tipo != Tipo::ParenDer {
                    campos.push(self.parametro("campo")?);
                    if self.ver().tipo != Tipo::Coma {
                        break;
                    }
                    self.avanzar();
                }
                self.esperar(Tipo::ParenDer, "')' para cerrar los datos de la variante")?;
            }
            self.esperar(Tipo::NuevaLinea, "el fin de la línea de la variante")?;
            variantes.push(Variante {
                nombre,
                campos,
                posicion,
            });
        }
        self.esperar(Tipo::Desindentar, "el fin de la enumeración")?;
        Ok(Enumeracion {
            nombre,
            variantes,
            posicion,
        })
    }

    /// Una estructura y sus métodos, que salen como funciones con el nombre de la
    /// estructura (ver `ast::nombre_de_metodo`) y `yo` como primer parámetro.
    fn estructura(&mut self) -> Result<(Estructura, Vec<Funcion>), Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Estructura, "la palabra estructura")?;
        let nombre = self.nombre("el nombre de la estructura")?;
        self.esperar(Tipo::DosPuntos, "':' después del nombre de la estructura")?;
        self.esperar(Tipo::NuevaLinea, "un salto de línea después de ':'")?;
        if self.ver().tipo != Tipo::Indentar {
            return Err(Error::nuevo(
                format!("la estructura '{nombre}' no tiene campos"),
                self.ver().posicion,
            )
            .con_ayuda("escribe cada campo en su propia línea, con sangría: nombre: Texto"));
        }
        self.avanzar();
        let mut campos = Vec::new();
        let mut metodos = Vec::new();
        while !matches!(self.ver().tipo, Tipo::Desindentar | Tipo::Fin) {
            match self.ver().tipo {
                Tipo::NuevaLinea => self.avanzar(),
                Tipo::Funcion => metodos.push(self.metodo(&nombre)?),
                _ => {
                    campos.push(self.parametro("campo")?);
                    self.esperar(Tipo::NuevaLinea, "el fin de la línea del campo")?;
                }
            }
        }
        self.esperar(Tipo::Desindentar, "el fin de la estructura")?;
        if campos.is_empty() {
            return Err(Error::nuevo(
                format!("la estructura '{nombre}' no tiene campos"),
                posicion,
            )
            .con_ayuda("escribe cada campo en su propia línea, con sangría: nombre: Texto"));
        }
        Ok((
            Estructura {
                nombre,
                campos,
                posicion,
            },
            metodos,
        ))
    }

    /// `función distancia(yo, otro: Punto) -> Decimal:` dentro de una estructura.
    fn metodo(&mut self, estructura: &str) -> Result<Funcion, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Funcion, "la palabra función")?;
        let nombre = self.nombre("el nombre del método")?;
        self.esperar(Tipo::ParenIzq, "'(' después del nombre del método")?;
        let posicion_yo = self.ver().posicion;
        if !matches!(&self.ver().tipo, Tipo::Identificador(yo) if yo == "yo") {
            return Err(Error::nuevo(
                format!("el primer parámetro del método '{nombre}' debe ser yo"),
                posicion_yo,
            )
            .con_ayuda(format!(
                "escribe función {nombre}(yo, ...): yo es el {estructura} con el que se llama el método"
            )));
        }
        self.avanzar();
        if self.ver().tipo == Tipo::DosPuntos {
            return Err(Error::nuevo("yo no lleva tipo", self.ver().posicion)
                .con_ayuda(format!("yo siempre es un {estructura}; quita el tipo")));
        }
        let mut parametros = vec![Parametro {
            nombre: "yo".to_string(),
            tipo: TipoEscrito {
                nombre: estructura.to_string(),
                argumentos: Vec::new(),
                posicion: posicion_yo,
            },
            posicion: posicion_yo,
        }];
        while self.ver().tipo == Tipo::Coma {
            self.avanzar();
            parametros.push(self.parametro("parámetro")?);
        }
        self.esperar(Tipo::ParenDer, "')' para cerrar los parámetros")?;
        let retorno = if self.ver().tipo == Tipo::Flecha {
            self.avanzar();
            Some(self.tipo_escrito()?)
        } else {
            None
        };
        self.esperar(Tipo::DosPuntos, "':' al final de la línea del método")?;
        let cuerpo = self.bloque("el método")?;
        Ok(Funcion {
            nombre: crate::ast::nombre_de_metodo(estructura, &nombre),
            parametros,
            retorno,
            cuerpo,
            posicion,
        })
    }

    fn funcion(&mut self) -> Result<Funcion, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Funcion, "la palabra función")?;
        let (nombre, parametros, retorno) = self.firma()?;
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

    /// El nombre, los parámetros y el tipo de regreso de una función, después de `función`.
    fn firma(&mut self) -> Result<(String, Vec<Parametro>, Option<TipoEscrito>), Error> {
        let nombre = self.nombre("el nombre de la función")?;
        self.esperar(Tipo::ParenIzq, "'(' después del nombre de la función")?;
        let mut parametros = Vec::new();
        if self.ver().tipo != Tipo::ParenDer {
            parametros.push(self.parametro("parámetro")?);
            while self.ver().tipo == Tipo::Coma {
                self.avanzar();
                parametros.push(self.parametro("parámetro")?);
            }
        }
        self.esperar(Tipo::ParenDer, "')' para cerrar los parámetros")?;
        let retorno = if self.ver().tipo == Tipo::Flecha {
            self.avanzar();
            Some(self.tipo_escrito()?)
        } else {
            None
        };
        Ok((nombre, parametros, retorno))
    }

    /// Un nombre con su tipo: un parámetro de función o un campo de estructura (`que`).
    fn parametro(&mut self, que: &str) -> Result<Parametro, Error> {
        let posicion = self.ver().posicion;
        let nombre = self.nombre(&format!("el nombre del {que}"))?;
        if self.ver().tipo != Tipo::DosPuntos {
            return Err(Error::nuevo(
                format!("al {que} '{nombre}' le falta su tipo"),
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
        let mut nombre = self.nombre("un tipo, como Entero o Texto")?;
        // `geometria.Punto`: los tipos de un módulo importado también se nombran sin él.
        if self.ver().tipo == Tipo::Punto
            && matches!(self.ver_siguiente().tipo, Tipo::Identificador(_))
        {
            self.avanzar();
            nombre = self.nombre("el nombre del tipo")?;
        }
        let argumentos = self.argumentos_de_tipo()?;
        Ok(TipoEscrito {
            nombre,
            argumentos,
            posicion,
        })
    }

    /// Los tipos entre corchetes de `Lista[Entero]`, si los hay.
    fn argumentos_de_tipo(&mut self) -> Result<Vec<TipoEscrito>, Error> {
        let mut argumentos = Vec::new();
        if self.ver().tipo == Tipo::CorcheteIzq {
            self.avanzar();
            argumentos.push(self.tipo_escrito()?);
            while self.ver().tipo == Tipo::Coma {
                self.avanzar();
                argumentos.push(self.tipo_escrito()?);
            }
            self.esperar(Tipo::CorcheteDer, "']' para cerrar los tipos")?;
        }
        Ok(argumentos)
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
                let variables = self.variables_de_para()?;
                let (iterable, en_secuencia) = separar_en_secuencia(self.expresion()?);
                self.esperar(Tipo::DosPuntos, "':' al final del para")?;
                let cuerpo = self.bloque("el para")?;
                Ok(Sentencia::Para {
                    variables,
                    iterable,
                    cuerpo,
                    en_secuencia,
                    posicion,
                })
            }
            Tipo::Regresa => {
                self.avanzar();
                let valor = if self.ver().tipo == Tipo::NuevaLinea {
                    None
                } else {
                    Some(self.expresion_o_tupla()?)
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
            Tipo::Coincidir => self.coincidir(),
            // `match(x)` o `match.campo` pueden ser una función o variable del usuario.
            Tipo::Identificador(nombre)
                if palabra_de_python(&nombre).is_some()
                    && !asigna_despues
                    && !matches!(
                        self.ver_siguiente().tipo,
                        Tipo::ParenIzq | Tipo::Punto | Tipo::CorcheteIzq
                    )
                    && !self.es_declaracion_con_tipo() =>
            {
                Err(self.palabra_de_python(&nombre))
            }
            Tipo::Caso => Err(
                Error::nuevo("este caso no está dentro de un coincidir", posicion)
                    .con_ayuda("los casos van con sangría debajo de coincidir valor:"),
            ),
            Tipo::Identificador(nombre) if self.ver_siguiente().tipo == Tipo::DosPuntos => {
                self.avanzar();
                self.avanzar();
                let tipo = self.tipo_escrito()?;
                if self.ver().tipo != Tipo::Asignar {
                    return Err(Error::nuevo(
                        format!("esperaba '=' y el valor inicial de '{nombre}'"),
                        self.ver().posicion,
                    )
                    .con_ayuda(format!("por ejemplo: {nombre}: {} = ...", tipo.nombre)));
                }
                self.avanzar();
                let valor = self.expresion_o_tupla()?;
                self.fin_de_linea()?;
                Ok(Sentencia::Asignacion {
                    destino: Box::new(Destino::Variable(nombre)),
                    tipo: Some(tipo),
                    operador: None,
                    valor,
                    posicion,
                })
            }
            Tipo::Identificador(_) if self.ver_siguiente().tipo == Tipo::Coma => {
                let mut nombres = vec![self.nombre("el nombre de una variable")?];
                while self.ver().tipo == Tipo::Coma {
                    self.avanzar();
                    nombres.push(self.nombre("el nombre de una variable después de la coma")?);
                }
                if self.ver().tipo != Tipo::Asignar {
                    return Err(Error::nuevo(
                        format!("esperaba '=' después de {}", nombres.join(", ")),
                        self.ver().posicion,
                    )
                    .con_ayuda("para repartir una tupla en variables escribe: a, b = tupla"));
                }
                self.avanzar();
                let valor = self.expresion_o_tupla()?;
                self.fin_de_linea()?;
                Ok(Sentencia::Desempacar {
                    nombres,
                    valor,
                    posicion,
                })
            }
            _ => {
                let expresion = self.expresion()?;
                let operador = match self.ver().tipo {
                    Tipo::Asignar => Some(None),
                    Tipo::MasIgual => Some(Some(OperadorBinario::Suma)),
                    Tipo::MenosIgual => Some(Some(OperadorBinario::Resta)),
                    Tipo::PorIgual => Some(Some(OperadorBinario::Multiplicacion)),
                    Tipo::EntreIgual => Some(Some(OperadorBinario::Division)),
                    Tipo::EntreEnteroIgual => Some(Some(OperadorBinario::DivisionEntera)),
                    Tipo::ResiduoIgual => Some(Some(OperadorBinario::Residuo)),
                    _ => None,
                };
                let Some(operador) = operador else {
                    self.fin_de_linea()?;
                    return Ok(Sentencia::Expresion(expresion));
                };
                let posicion_operador = self.ver().posicion;
                let destino = destino(expresion, posicion_operador)?;
                self.avanzar();
                let valor = self.expresion_o_tupla()?;
                self.fin_de_linea()?;
                Ok(Sentencia::Asignacion {
                    destino: Box::new(destino),
                    tipo: None,
                    operador,
                    valor,
                    posicion,
                })
            }
        }
    }

    /// Una expresión, o varias separadas por comas, que forman una tupla: `regresa a, b`.
    fn expresion_o_tupla(&mut self) -> Result<Expresion, Error> {
        let posicion = self.ver().posicion;
        let primera = self.expresion()?;
        if self.ver().tipo != Tipo::Coma {
            return Ok(primera);
        }
        let mut elementos = vec![primera];
        while self.ver().tipo == Tipo::Coma {
            self.avanzar();
            elementos.push(self.expresion()?);
        }
        Ok(Expresion::Tupla {
            elementos,
            posicion,
        })
    }

    /// `x en`, `clave, valor en` o `a, b, c en` (una lista de tuplas), en un `para` o en
    /// una comprensión.
    fn variables_de_para(&mut self) -> Result<Vec<String>, Error> {
        let mut variables = vec![self.nombre("el nombre de la variable del para")?];
        while self.ver().tipo == Tipo::Coma {
            self.avanzar();
            variables.push(self.nombre("el nombre de la siguiente variable del para")?);
        }
        self.esperar(Tipo::En, "la palabra en, como en: para i en rango(10)")?;
        Ok(variables)
    }

    fn coincidir(&mut self) -> Result<Sentencia, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::Coincidir, "la palabra coincidir")?;
        let valor = self.expresion()?;
        self.esperar(Tipo::DosPuntos, "':' al final del coincidir")?;
        self.esperar(Tipo::NuevaLinea, "un salto de línea después de ':'")?;
        if self.ver().tipo != Tipo::Indentar {
            return Err(
                Error::nuevo("el coincidir no tiene casos", self.ver().posicion)
                    .con_ayuda("escribe cada caso con sangría: caso valor:"),
            );
        }
        self.avanzar();
        let mut casos = Vec::new();
        while !matches!(self.ver().tipo, Tipo::Desindentar | Tipo::Fin) {
            let posicion = self.ver().posicion;
            if self.ver().tipo != Tipo::Caso {
                return Err(Error::nuevo(
                    format!(
                        "dentro de un coincidir solo van casos, y encontré {}",
                        describir(&self.ver().tipo)
                    ),
                    posicion,
                )
                .con_ayuda("cada opción empieza con caso, por ejemplo: caso 1:"));
            }
            self.avanzar();
            let patron = self.patron()?;
            self.esperar(Tipo::DosPuntos, "':' al final del caso")?;
            let cuerpo = self.bloque("el caso")?;
            casos.push(Caso {
                patron,
                cuerpo,
                posicion,
            });
        }
        self.esperar(Tipo::Desindentar, "el fin del coincidir")?;
        Ok(Sentencia::Coincidir {
            valor,
            casos,
            posicion,
        })
    }

    fn patron(&mut self) -> Result<Patron, Error> {
        let token = self.ver().clone();
        match token.tipo {
            Tipo::Nada => {
                self.avanzar();
                Ok(Patron::Nada)
            }
            Tipo::Identificador(nombre) if nombre == "_" => {
                self.avanzar();
                Ok(Patron::Comodin)
            }
            Tipo::Identificador(mut nombre) => {
                self.avanzar();
                // `caso Forma.Circulo(r):` se acepta igual que `caso Circulo(r):`.
                if self.ver().tipo == Tipo::Punto {
                    self.avanzar();
                    nombre = self.nombre("el nombre de la variante")?;
                }
                let mut enlaces = Vec::new();
                if self.ver().tipo == Tipo::ParenIzq {
                    self.avanzar();
                    while self.ver().tipo != Tipo::ParenDer {
                        let enlace = self.nombre("un nombre o _ para cada dato del caso")?;
                        enlaces.push((enlace != "_").then_some(enlace));
                        if self.ver().tipo != Tipo::Coma {
                            break;
                        }
                        self.avanzar();
                    }
                    self.esperar(Tipo::ParenDer, "')' para cerrar los datos del caso")?;
                }
                Ok(Patron::Variante { nombre, enlaces })
            }
            Tipo::Entero(_)
            | Tipo::Decimal(_)
            | Tipo::Texto(_)
            | Tipo::Verdadero
            | Tipo::Falso
            | Tipo::Menos => Ok(Patron::Literal(self.signo()?)),
            otro => Err(Error::nuevo(
                format!("esperaba un caso y encontré {}", describir(&otro)),
                token.posicion,
            )
            .con_ayuda("un caso puede ser un valor (caso 1:), una variante (caso Circulo(r):) o _ para todo lo demás")),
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
        if let (Tipo::Identificador(parametro), Tipo::FlechaDoble) =
            (&self.ver().tipo, &self.ver_siguiente().tipo)
        {
            let parametro = parametro.clone();
            let posicion = self.ver().posicion;
            self.avanzar();
            self.avanzar();
            let cuerpo = self.expresion()?;
            return Ok(Expresion::Funcion {
                parametros: vec![parametro],
                cuerpo: Box::new(cuerpo),
                posicion,
            });
        }
        if let Some(parametros) = self.parametros_de_anonima() {
            let posicion = self.ver().posicion;
            // `(`, los nombres con sus comas, `)` y `=>`.
            let saltar = 3 + parametros.len() + parametros.len().saturating_sub(1);
            for _ in 0..saltar {
                self.avanzar();
            }
            let cuerpo = self.expresion()?;
            return Ok(Expresion::Funcion {
                parametros,
                cuerpo: Box::new(cuerpo),
                posicion,
            });
        }
        self.o()
    }

    /// Si lo que sigue es `(a, b) =>` o `() =>`, los nombres de los parámetros.
    fn parametros_de_anonima(&self) -> Option<Vec<String>> {
        let token = |k: usize| self.tokens.get(self.actual + k).map(|t| &t.tipo);
        if token(0) != Some(&Tipo::ParenIzq) {
            return None;
        }
        let mut nombres = Vec::new();
        let mut k = 1;
        if token(k) != Some(&Tipo::ParenDer) {
            loop {
                let Some(Tipo::Identificador(nombre)) = token(k) else {
                    return None;
                };
                nombres.push(nombre.clone());
                k += 1;
                match token(k) {
                    Some(Tipo::Coma) => k += 1,
                    Some(Tipo::ParenDer) => break,
                    _ => return None,
                }
            }
        }
        (token(k + 1) == Some(&Tipo::FlechaDoble)).then_some(nombres)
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
        let Some(operador) = self.operador_comparacion() else {
            return Ok(izquierda);
        };
        let posicion = self.ver().posicion;
        self.avanzar();
        if operador == OperadorBinario::NoEn {
            self.avanzar();
        }
        let derecha = self.suma()?;
        if self.operador_comparacion().is_some() {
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
        self.potencia()
    }

    /// `base ** exponente`, que se agrupa a la derecha y pesa más que el signo, como en
    /// Python: `-2 ** 2` es `-(2 ** 2)` y `2 ** 3 ** 2` es `2 ** (3 ** 2)`.
    fn potencia(&mut self) -> Result<Expresion, Error> {
        let base = self.sufijos()?;
        if self.ver().tipo != Tipo::Potencia {
            return Ok(base);
        }
        let posicion = self.ver().posicion;
        self.avanzar();
        let exponente = self.signo()?;
        Ok(binaria(
            OperadorBinario::Potencia,
            base,
            exponente,
            posicion,
        ))
    }

    /// Un valor seguido de `.campo`, `.método(...)` o `[índice]`, en cualquier orden.
    fn sufijos(&mut self) -> Result<Expresion, Error> {
        let mut expresion = self.primario()?;
        loop {
            match self.ver().tipo {
                Tipo::Punto => {
                    self.avanzar();
                    let posicion = self.ver().posicion;
                    let nombre = self.nombre("el nombre de un campo o método después del punto")?;
                    if self.ver().tipo == Tipo::ParenIzq {
                        let argumentos = self.argumentos()?;
                        expresion = Expresion::Metodo {
                            objeto: Box::new(expresion),
                            nombre,
                            argumentos,
                            posicion,
                        };
                    } else {
                        expresion = Expresion::Campo {
                            objeto: Box::new(expresion),
                            nombre,
                            posicion,
                        };
                    }
                }
                Tipo::CorcheteIzq => {
                    let posicion = self.ver().posicion;
                    self.avanzar();
                    let indice = self.expresion()?;
                    self.esperar(Tipo::CorcheteDer, "']' para cerrar el índice")?;
                    expresion = Expresion::Indice {
                        objeto: Box::new(expresion),
                        indice: Box::new(indice),
                        posicion,
                    };
                }
                Tipo::Pregunta => {
                    let posicion = self.ver().posicion;
                    self.avanzar();
                    expresion = Expresion::Probar {
                        valor: Box::new(expresion),
                        posicion,
                    };
                }
                _ => return Ok(expresion),
            }
        }
    }

    /// `( [argumento { "," argumento }] )`, donde cada argumento puede llevar nombre.
    fn argumentos(&mut self) -> Result<Vec<Argumento>, Error> {
        self.esperar(Tipo::ParenIzq, "'('")?;
        let mut argumentos = Vec::new();
        while self.ver().tipo != Tipo::ParenDer {
            let posicion = self.ver().posicion;
            let nombre = match (&self.ver().tipo, &self.ver_siguiente().tipo) {
                (Tipo::Identificador(nombre), Tipo::Asignar) => {
                    let nombre = nombre.clone();
                    self.avanzar();
                    self.avanzar();
                    Some(nombre)
                }
                _ => None,
            };
            let valor = self.expresion()?;
            argumentos.push(Argumento {
                nombre,
                valor,
                posicion,
            });
            if self.ver().tipo != Tipo::Coma {
                break;
            }
            self.avanzar();
        }
        self.esperar(Tipo::ParenDer, "')' para cerrar la llamada")?;
        Ok(argumentos)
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
            Tipo::Nada => {
                self.avanzar();
                Ok(Expresion::Nada { posicion })
            }
            Tipo::LlaveIzq => self.diccionario(),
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
                            match separar_formato(&fuente) {
                                Some((expresion, formato)) => {
                                    let lugar = Posicion {
                                        linea: posicion.linea,
                                        columna: posicion.columna + expresion.chars().count() + 1,
                                    };
                                    expresion_incrustada(expresion, posicion).map(|e| {
                                        ParteTexto::Formateada(e, formato.to_string(), lugar)
                                    })
                                }
                                None => expresion_incrustada(&fuente, posicion)
                                    .map(ParteTexto::Expresion),
                            }
                        }
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Expresion::Texto { partes, posicion })
            }
            Tipo::Identificador(nombre) => {
                if es_tipo_generico(&nombre) && self.ver_siguiente().tipo == Tipo::CorcheteIzq {
                    let tipo = self.tipo_escrito()?;
                    if self.ver().tipo != Tipo::ParenIzq {
                        return Err(Error::nuevo(
                            format!("esperaba '(' para crear un {}", tipo.nombre),
                            self.ver().posicion,
                        )
                        .con_ayuda("por ejemplo: numeros = Lista[Entero]()"));
                    }
                    let argumentos = self.argumentos()?;
                    return Ok(Expresion::Construir {
                        tipo,
                        argumentos,
                        posicion,
                    });
                }
                self.avanzar();
                if self.ver().tipo != Tipo::ParenIzq {
                    return Ok(Expresion::Variable { nombre, posicion });
                }
                let argumentos = self.argumentos()?;
                Ok(Expresion::Llamada {
                    nombre,
                    argumentos,
                    posicion,
                })
            }
            Tipo::CorcheteIzq => {
                self.avanzar();
                let mut elementos = Vec::new();
                while self.ver().tipo != Tipo::CorcheteDer {
                    elementos.push(self.expresion()?);
                    if elementos.len() == 1 && self.ver().tipo == Tipo::Para {
                        return self.comprension(elementos.remove(0), posicion);
                    }
                    if self.ver().tipo != Tipo::Coma {
                        break;
                    }
                    self.avanzar();
                }
                self.esperar(Tipo::CorcheteDer, "']' para cerrar la lista")?;
                Ok(Expresion::Lista {
                    elementos,
                    posicion,
                })
            }
            Tipo::ParenIzq => {
                self.avanzar();
                let expresion = self.expresion()?;
                if self.ver().tipo != Tipo::Coma {
                    self.esperar(Tipo::ParenDer, "')' para cerrar el paréntesis")?;
                    return Ok(expresion);
                }
                let mut elementos = vec![expresion];
                while self.ver().tipo == Tipo::Coma {
                    self.avanzar();
                    if self.ver().tipo == Tipo::ParenDer {
                        break;
                    }
                    elementos.push(self.expresion()?);
                }
                self.esperar(Tipo::ParenDer, "')' para cerrar la tupla")?;
                Ok(Expresion::Tupla {
                    elementos,
                    posicion,
                })
            }
            Tipo::Mas if self.anterior() == Some(&Tipo::Mas) => {
                Err(Error::nuevo("Culebra no tiene el operador ++", posicion)
                    .con_ayuda("para sumar uno escribe: x += 1"))
            }
            Tipo::NuevaLinea if self.anterior() == Some(&Tipo::Menos) => {
                Err(Error::nuevo("a esta resta le falta un valor", posicion)
                    .con_ayuda("Culebra no tiene el operador --; para restar uno escribe: x -= 1"))
            }
            otro => Err(Error::nuevo(
                format!("esperaba un valor y encontré {}", describir(&otro)),
                posicion,
            )),
        }
    }

    fn operador_comparacion(&self) -> Option<OperadorBinario> {
        Some(match self.ver().tipo {
            Tipo::Igual => OperadorBinario::Igual,
            Tipo::Distinto => OperadorBinario::Distinto,
            Tipo::Menor => OperadorBinario::Menor,
            Tipo::MenorIgual => OperadorBinario::MenorIgual,
            Tipo::Mayor => OperadorBinario::Mayor,
            Tipo::MayorIgual => OperadorBinario::MayorIgual,
            Tipo::En => OperadorBinario::En,
            Tipo::No if self.ver_siguiente().tipo == Tipo::En => OperadorBinario::NoEn,
            _ => return None,
        })
    }

    fn comprension(&mut self, elemento: Expresion, posicion: Posicion) -> Result<Expresion, Error> {
        self.esperar(Tipo::Para, "la palabra para")?;
        let variables = self.variables_de_para()?;
        let coleccion = self.o()?;
        let condicion = if self.ver().tipo == Tipo::Si {
            self.avanzar();
            Some(Box::new(self.expresion()?))
        } else {
            None
        };
        self.esperar(Tipo::CorcheteDer, "']' para cerrar la lista")?;
        Ok(Expresion::Comprension {
            elemento: Box::new(elemento),
            variables,
            coleccion: Box::new(coleccion),
            condicion,
            posicion,
        })
    }

    fn diccionario(&mut self) -> Result<Expresion, Error> {
        let posicion = self.ver().posicion;
        self.esperar(Tipo::LlaveIzq, "'{'")?;
        let mut pares = Vec::new();
        while self.ver().tipo != Tipo::LlaveDer {
            let clave = self.expresion()?;
            self.esperar(Tipo::DosPuntos, "':' entre la clave y el valor")?;
            let valor = self.expresion()?;
            pares.push((clave, valor));
            if self.ver().tipo != Tipo::Coma {
                break;
            }
            self.avanzar();
        }
        self.esperar(Tipo::LlaveDer, "'}' para cerrar el diccionario")?;
        Ok(Expresion::Diccionario { pares, posicion })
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
            return Ok(());
        }
        let error = Error::nuevo(
            format!("esperaba {que} y encontré {}", describir(&self.ver().tipo)),
            self.ver().posicion,
        );
        Err(
            if tipo == Tipo::DosPuntos && self.ver().tipo == Tipo::NuevaLinea {
                error.con_ayuda(
                    "la línea que abre un bloque termina en dos puntos, por ejemplo: si x > 0:",
                )
            } else {
                error
            },
        )
    }

    /// El error para una palabra que se escribe así en Python, con su equivalente en Culebra.
    fn palabra_de_python(&self, nombre: &str) -> Error {
        let culebra = palabra_de_python(nombre).unwrap_or_default();
        Error::nuevo(
            format!("'{nombre}' no es una palabra de Culebra"),
            self.ver().posicion,
        )
        .con_ayuda(format!("en Culebra se escribe {culebra}"))
    }

    fn ver(&self) -> &Token {
        // El análisis léxico siempre termina con `Fin`, así que el último token existe.
        &self.tokens[self.actual.min(self.tokens.len() - 1)]
    }

    /// `nombre: Tipo = valor`, a diferencia de `else:` al final de una línea.
    fn es_declaracion_con_tipo(&self) -> bool {
        self.ver_siguiente().tipo == Tipo::DosPuntos
            && self
                .tokens
                .get(self.actual + 2)
                .is_some_and(|token| token.tipo != Tipo::NuevaLinea)
    }

    fn anterior(&self) -> Option<&Tipo> {
        self.actual
            .checked_sub(1)
            .map(|indice| &self.tokens[indice].tipo)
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
/// Separa `x:.2f` en la expresión y su formato: en el primer `:` fuera de paréntesis,
/// corchetes y textos, sin contar `::`.
fn separar_formato(fuente: &str) -> Option<(&str, &str)> {
    let mut profundidad = 0i32;
    let mut en_texto = false;
    let bytes = fuente.as_bytes();
    for (i, c) in fuente.char_indices() {
        match c {
            '"' => en_texto = !en_texto,
            _ if en_texto => {}
            '(' | '[' | '{' => profundidad += 1,
            ')' | ']' | '}' => profundidad -= 1,
            ':' if profundidad == 0 => {
                let pegado = |j: usize| bytes.get(j) == Some(&b':');
                if pegado(i + 1) || (i > 0 && pegado(i - 1)) {
                    continue;
                }
                return Some((&fuente[..i], &fuente[i + 1..]));
            }
            _ => {}
        }
    }
    None
}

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

/// Convierte la expresión a la izquierda de un `=` en el lugar donde se guarda el valor.
fn destino(expresion: Expresion, posicion: Posicion) -> Result<Destino, Error> {
    match expresion {
        Expresion::Variable { nombre, .. } => Ok(Destino::Variable(nombre)),
        Expresion::Indice { objeto, indice, .. } => Ok(Destino::Indice {
            objeto: *objeto,
            indice: *indice,
        }),
        Expresion::Campo { objeto, nombre, .. } => Ok(Destino::Campo {
            objeto: *objeto,
            campo: nombre,
        }),
        _ => Err(Error::nuevo("aquí no se puede asignar", posicion).con_ayuda(
            "se asigna a una variable (x = 1), a un elemento (lista[0] = 1) o a un campo (p.x = 1); para comparar usa ==",
        )),
    }
}

/// Las palabras clave de Python que alguien que viene de Python escribe por costumbre al
/// inicio de una línea, con su equivalente en Culebra.
fn palabra_de_python(nombre: &str) -> Option<&'static str> {
    match nombre {
        "if" | "elif" | "else" | "while" | "for" | "def" | "return" | "break" | "continue"
        | "class" | "import" | "from" | "match" | "case" => sugerencias::de_python(nombre),
        _ => None,
    }
}

/// Los tipos que se escriben con argumentos entre corchetes y se pueden construir vacíos.
fn es_tipo_generico(nombre: &str) -> bool {
    matches!(
        nombre,
        "Lista" | "Diccionario" | "Opción" | "Opcion" | "Resultado"
    )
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
            | Tipo::Estructura
            | Tipo::Enumeracion
            | Tipo::Coincidir
            | Tipo::Caso
            | Tipo::Nada
            | Tipo::Usar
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
        Tipo::Estructura => "la palabra estructura",
        Tipo::Enumeracion => "la palabra enumeración",
        Tipo::Coincidir => "la palabra coincidir",
        Tipo::Caso => "la palabra caso",
        Tipo::Nada => "la palabra nada",
        Tipo::Usar => "la palabra usar",
        Tipo::Verdadero => "la palabra verdadero",
        Tipo::Falso => "la palabra falso",
        Tipo::Y => "la palabra y",
        Tipo::O => "la palabra o",
        Tipo::No => "la palabra no",
        Tipo::Texto(_) => "un texto",
        Tipo::ParenIzq => "'('",
        Tipo::ParenDer => "')'",
        Tipo::CorcheteIzq => "'['",
        Tipo::CorcheteDer => "']'",
        Tipo::Punto => "'.'",
        Tipo::Pregunta => "'?'",
        Tipo::LlaveIzq => "'{'",
        Tipo::LlaveDer => "'}'",
        Tipo::FlechaDoble => "'=>'",
        Tipo::DobleDosPuntos => "'::'",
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
        Tipo::Potencia => "'**'",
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

/// `para x en coleccion en secuencia` se lee primero como `coleccion en secuencia`, la
/// pregunta de pertenencia; aquí se separa la marca de la colección.
fn separar_en_secuencia(iterable: Expresion) -> (Expresion, bool) {
    match iterable {
        Expresion::Binaria {
            operador: OperadorBinario::En,
            izquierda,
            derecha,
            ..
        } if matches!(&*derecha, Expresion::Variable { nombre, .. } if nombre == "secuencia") => {
            (*izquierda, true)
        }
        otra => (otra, false),
    }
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

    #[test]
    fn usar_un_crate_con_version_y_firmas() {
        let p = programa(
            "usar rust::strsim \"0.11\"\n    función levenshtein(a: Texto, b: Texto) -> Entero\n\n    función limpiar()\nfunción principal():\n    imprimir(1)\n",
        )
        .unwrap();
        let uso = &p.usos[0];
        assert_eq!(uso.ruta, ["rust", "strsim"]);
        assert_eq!(uso.version.as_deref(), Some("0.11"));
        let nombres: Vec<&str> = uso.funciones.iter().map(|f| f.nombre.as_str()).collect();
        assert_eq!(nombres, ["levenshtein", "limpiar"]);
        assert_eq!(uso.funciones[0].parametros.len(), 2);
        assert!(uso.funciones[1].retorno.is_none());
        assert_eq!(p.funciones.len(), 1);
    }

    #[test]
    fn para_en_secuencia_se_separa_de_la_coleccion() {
        let Sentencia::Para {
            iterable,
            en_secuencia,
            ..
        } = cuerpo("    para i en rango(3) en secuencia:\n        imprimir(i)\n").remove(0)
        else {
            panic!("esperaba un para");
        };
        assert!(en_secuencia);
        assert!(matches!(iterable, Expresion::Llamada { .. }));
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
                format!("{nombre}({})", argumentos_forma(argumentos))
            }
            Expresion::Metodo {
                objeto,
                nombre,
                argumentos,
                ..
            } => format!(
                "{}.{nombre}({})",
                forma(objeto),
                argumentos_forma(argumentos)
            ),
            Expresion::Campo { objeto, nombre, .. } => format!("{}.{nombre}", forma(objeto)),
            Expresion::Indice { objeto, indice, .. } => {
                format!("{}[{}]", forma(objeto), forma(indice))
            }
            Expresion::Lista { elementos, .. } => {
                let elementos: Vec<_> = elementos.iter().map(forma).collect();
                format!("[{}]", elementos.join(", "))
            }
            otra => format!("{otra:?}"),
        }
    }

    fn argumentos_forma(argumentos: &[Argumento]) -> String {
        let partes: Vec<String> = argumentos
            .iter()
            .map(|argumento| match &argumento.nombre {
                Some(nombre) => format!("{nombre}={}", forma(&argumento.valor)),
                None => forma(&argumento.valor),
            })
            .collect();
        partes.join(", ")
    }

    #[test]
    fn sufijos_encadenados() {
        assert_eq!(
            forma(&expresion("a.b[0].c(1, x=2).d")),
            "a.b[0].c(1, x=2).d"
        );
        assert_eq!(
            forma(&expresion("-a[0] * [1, 2][1]")),
            "((-a[0]) * [1, 2][1])"
        );
    }

    #[test]
    fn en_y_no_en_son_comparaciones() {
        assert_eq!(
            forma(&expresion("x + 1 en l y z no en m")),
            "(((x + 1) en l) y (z no en m))"
        );
    }

    #[test]
    fn constructor_de_lista_vacia() {
        let Expresion::Construir { tipo, .. } = expresion("Lista[Lista[Texto]]()") else {
            panic!("esperaba un constructor");
        };
        assert_eq!(tipo.nombre, "Lista");
        assert_eq!(tipo.argumentos[0].argumentos[0].nombre, "Texto");
    }

    #[test]
    fn asignar_a_elementos_y_campos() {
        let programa = programa("función principal():\n    l[0] += 1\n    p.x = 2\n").unwrap();
        let cuerpo = &programa.funciones[0].cuerpo;
        let Sentencia::Asignacion {
            destino, operador, ..
        } = &cuerpo[0]
        else {
            panic!("esperaba una asignación");
        };
        assert!(matches!(destino.as_ref(), Destino::Indice { .. }));
        assert_eq!(*operador, Some(OperadorBinario::Suma));
        let Sentencia::Asignacion { destino, .. } = &cuerpo[1] else {
            panic!("esperaba una asignación");
        };
        assert!(matches!(destino.as_ref(), Destino::Campo { campo, .. } if campo == "x"));
    }

    #[test]
    fn no_se_asigna_a_una_llamada() {
        let error = programa("función principal():\n    f() = 2\n").unwrap_err();
        assert_eq!(error.mensaje, "aquí no se puede asignar");
    }

    #[test]
    fn estructura_con_campos() {
        let programa = programa(
            "estructura Punto:\n    x: Decimal\n    etiquetas: Lista[Texto]\nfunción principal():\n    regresa\n",
        )
        .unwrap();
        assert_eq!(programa.estructuras[0].nombre, "Punto");
        assert_eq!(
            programa.estructuras[0].campos[1].tipo.argumentos[0].nombre,
            "Texto"
        );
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
        assert!(matches!(&sentencias[0], Sentencia::Para { variables, .. } if variables == &["i"]));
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
