//! Revisión de nombres y tipos. Convierte el árbol del programa en la representación
//! intermedia de [`crate::ir`], o explica en español por qué el programa no tiene sentido.
//!
//! Si esta etapa aprueba un programa y rustc lo rechaza, es un error de Culebra, no del usuario.

use std::collections::{HashMap, HashSet};

use crate::ast::{self, OperadorBinario, OperadorUnario};
use crate::error::{Error, Posicion};
use crate::ir::{self, FormaExpresion, FormaSentencia, Parte, Tipo};

/// Nombres que Culebra ya usa para sus funciones integradas.
const INTEGRADAS: [&str; 6] = [
    "imprimir", "texto", "entero", "decimal", "longitud", "rango",
];

pub fn revisar(programa: &ast::Programa) -> Result<ir::Programa, Error> {
    let mut firmas: HashMap<String, Firma> = HashMap::new();
    for funcion in &programa.funciones {
        if INTEGRADAS.contains(&funcion.nombre.as_str()) {
            return Err(Error::nuevo(
                format!("'{}' ya es una función de Culebra", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda("elige otro nombre para tu función"));
        }
        let mut parametros = Vec::new();
        let mut vistos = HashSet::new();
        for parametro in &funcion.parametros {
            if !vistos.insert(parametro.nombre.as_str()) {
                return Err(Error::nuevo(
                    format!("el parámetro '{}' está repetido", parametro.nombre),
                    parametro.posicion,
                ));
            }
            parametros.push((parametro.nombre.clone(), tipo_escrito(&parametro.tipo)?));
        }
        let retorno = match &funcion.retorno {
            Some(tipo) => tipo_escrito(tipo)?,
            None => Tipo::Nada,
        };
        let firma = Firma {
            parametros,
            retorno,
            posicion: funcion.posicion,
        };
        if let Some(anterior) = firmas.insert(funcion.nombre.clone(), firma) {
            return Err(Error::nuevo(
                format!("la función '{}' ya existe", funcion.nombre),
                funcion.posicion,
            )
            .con_ayuda(format!(
                "la primera definición está en la línea {}",
                anterior.posicion.linea
            )));
        }
    }

    match firmas.get("principal") {
        None => {
            return Err(Error::nuevo(
                "el programa no tiene función principal",
                Posicion {
                    linea: 1,
                    columna: 1,
                },
            )
            .con_ayuda("el programa empieza en función principal(): agrégala"));
        }
        Some(firma) if !firma.parametros.is_empty() || firma.retorno != Tipo::Nada => {
            return Err(Error::nuevo(
                "la función principal no recibe parámetros ni regresa valores",
                firma.posicion,
            )
            .con_ayuda("escríbela así: función principal():"));
        }
        Some(_) => {}
    }

    let mut funciones = Vec::new();
    for funcion in &programa.funciones {
        let firma = &firmas[&funcion.nombre];
        let mut revisor = Revisor {
            firmas: &firmas,
            retorno: firma.retorno,
            ambitos: vec![firma.parametros.iter().cloned().collect()],
            cerradas: HashMap::new(),
            ciclos: 0,
        };
        let cuerpo = revisor.bloque_sin_ambito(&funcion.cuerpo)?;
        if firma.retorno != Tipo::Nada && !siempre_regresa(&cuerpo) {
            return Err(Error::nuevo(
                format!(
                    "la función '{}' no regresa un {} en todos los caminos",
                    funcion.nombre,
                    firma.retorno.nombre()
                ),
                funcion.posicion,
            )
            .con_ayuda("asegúrate de que cada camino termine con regresa; por ejemplo, agrega un regresa al final"));
        }
        funciones.push(ir::Funcion {
            nombre: funcion.nombre.clone(),
            parametros: firma.parametros.clone(),
            retorno: firma.retorno,
            cuerpo,
        });
    }
    Ok(ir::Programa { funciones })
}

struct Firma {
    parametros: Vec<(String, Tipo)>,
    retorno: Tipo,
    posicion: Posicion,
}

struct Revisor<'a> {
    firmas: &'a HashMap<String, Firma>,
    retorno: Tipo,
    /// Variables visibles, del ámbito más externo (los parámetros) al más interno.
    ambitos: Vec<HashMap<String, Tipo>>,
    /// Variables que existieron en un bloque que ya se cerró, para explicar mejor el error
    /// cuando alguien las usa fuera de él.
    cerradas: HashMap<String, Tipo>,
    ciclos: usize,
}

impl Revisor<'_> {
    fn bloque(&mut self, sentencias: &[ast::Sentencia]) -> Result<Vec<ir::Sentencia>, Error> {
        self.ambitos.push(HashMap::new());
        let resultado = self.bloque_sin_ambito(sentencias);
        if let Some(ambito) = self.ambitos.pop() {
            self.cerradas.extend(ambito);
        }
        resultado
    }

    fn bloque_sin_ambito(
        &mut self,
        sentencias: &[ast::Sentencia],
    ) -> Result<Vec<ir::Sentencia>, Error> {
        sentencias.iter().map(|s| self.sentencia(s)).collect()
    }

    fn sentencia(&mut self, sentencia: &ast::Sentencia) -> Result<ir::Sentencia, Error> {
        let linea = sentencia.posicion().linea;
        let forma = match sentencia {
            ast::Sentencia::Expresion(expresion) => {
                if !matches!(expresion, ast::Expresion::Llamada { .. }) {
                    return Err(Error::nuevo("este valor no se usa", expresion.posicion())
                        .con_ayuda("para mostrarlo en pantalla, usa imprimir(...); para guardarlo, asígnalo a una variable"));
                }
                FormaSentencia::Expresion(self.expresion(expresion)?)
            }
            ast::Sentencia::Asignacion {
                nombre,
                operador,
                valor,
                posicion,
            } => self.asignacion(nombre, *operador, valor, *posicion)?,
            ast::Sentencia::Si { ramas, sino, .. } => {
                let ramas = ramas
                    .iter()
                    .map(|(condicion, cuerpo)| {
                        Ok((self.condicion(condicion)?, self.bloque(cuerpo)?))
                    })
                    .collect::<Result<_, Error>>()?;
                let sino = sino
                    .as_ref()
                    .map(|cuerpo| self.bloque(cuerpo))
                    .transpose()?;
                FormaSentencia::Si { ramas, sino }
            }
            ast::Sentencia::Mientras {
                condicion, cuerpo, ..
            } => {
                let condicion = self.condicion(condicion)?;
                self.ciclos += 1;
                let cuerpo = self.bloque(cuerpo);
                self.ciclos -= 1;
                FormaSentencia::Mientras {
                    condicion,
                    cuerpo: cuerpo?,
                }
            }
            ast::Sentencia::Para {
                variable,
                iterable,
                cuerpo,
                ..
            } => self.para(variable, iterable, cuerpo)?,
            ast::Sentencia::Regresa { valor, posicion } => {
                self.regresa(valor.as_ref(), *posicion)?
            }
            ast::Sentencia::Romper(posicion) | ast::Sentencia::Continuar(posicion) => {
                let es_romper = matches!(sentencia, ast::Sentencia::Romper(_));
                if self.ciclos == 0 {
                    let palabra = if es_romper { "romper" } else { "continuar" };
                    return Err(Error::nuevo(
                        format!("{palabra} solo se puede usar dentro de un mientras o un para"),
                        *posicion,
                    ));
                }
                if es_romper {
                    FormaSentencia::Romper
                } else {
                    FormaSentencia::Continuar
                }
            }
        };
        Ok(ir::Sentencia { linea, forma })
    }

    fn asignacion(
        &mut self,
        nombre: &str,
        operador: Option<OperadorBinario>,
        valor: &ast::Expresion,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        let actual = self.buscar(nombre);
        let valor = match operador {
            None => self.valor(valor)?,
            Some(operador) => {
                if actual.is_none() {
                    return Err(Error::nuevo(
                        format!("la variable '{nombre}' no existe todavía"),
                        posicion,
                    )
                    .con_ayuda(format!(
                        "dale un valor inicial antes, por ejemplo {nombre} = 0"
                    )));
                }
                let combinada = ast::Expresion::Binaria {
                    operador,
                    izquierda: Box::new(ast::Expresion::Variable {
                        nombre: nombre.to_string(),
                        posicion,
                    }),
                    derecha: Box::new(valor.clone()),
                    posicion,
                };
                self.valor(&combinada)?
            }
        };

        match actual {
            Some(tipo) => {
                let valor = convertir(valor, tipo).map_err(|valor| {
                    Error::nuevo(
                        format!(
                            "la variable '{nombre}' es {} y le quieres guardar un {}",
                            tipo.nombre(),
                            valor.tipo.nombre()
                        ),
                        posicion,
                    )
                    .con_ayuda("una variable conserva el tipo con el que se creó; usa otra variable o convierte el valor")
                })?;
                Ok(FormaSentencia::Asignar {
                    nombre: nombre.to_string(),
                    valor,
                })
            }
            None => {
                let tipo = valor.tipo;
                self.declarar(nombre, tipo);
                Ok(FormaSentencia::Declarar {
                    nombre: nombre.to_string(),
                    tipo,
                    valor,
                })
            }
        }
    }

    fn para(
        &mut self,
        variable: &str,
        iterable: &ast::Expresion,
        cuerpo: &[ast::Sentencia],
    ) -> Result<FormaSentencia, Error> {
        let ast::Expresion::Llamada {
            nombre,
            argumentos,
            posicion,
        } = iterable
        else {
            return Err(
                Error::nuevo("por ahora para solo recorre un rango", iterable.posicion())
                    .con_ayuda(
                        "usa para i en rango(10), rango(inicio, fin) o rango(inicio, fin, paso)",
                    ),
            );
        };
        if nombre != "rango" {
            return Err(
                Error::nuevo("por ahora para solo recorre un rango", *posicion).con_ayuda(
                    "usa para i en rango(10), rango(inicio, fin) o rango(inicio, fin, paso)",
                ),
            );
        }
        let mut valores = Vec::new();
        for argumento in argumentos {
            let valor = self.valor(argumento)?;
            if valor.tipo != Tipo::Entero {
                return Err(Error::nuevo(
                    format!(
                        "rango necesita Enteros y recibió un {}",
                        valor.tipo.nombre()
                    ),
                    argumento.posicion(),
                ));
            }
            valores.push(valor);
        }
        let cero = || ir::Expresion {
            tipo: Tipo::Entero,
            forma: FormaExpresion::Entero(0),
        };
        let mut valores = valores.into_iter();
        let (inicio, fin, paso) = match argumentos.len() {
            1 => (cero(), valores.next(), None),
            2 | 3 => (
                valores.next().unwrap_or_else(cero),
                valores.next(),
                valores.next(),
            ),
            n => {
                return Err(Error::nuevo(
                    format!("rango recibe de 1 a 3 argumentos y le diste {n}"),
                    *posicion,
                ));
            }
        };
        let fin = fin.unwrap_or_else(cero);

        self.ambitos
            .push(HashMap::from([(variable.to_string(), Tipo::Entero)]));
        self.ciclos += 1;
        let cuerpo = self.bloque_sin_ambito(cuerpo);
        self.ciclos -= 1;
        if let Some(ambito) = self.ambitos.pop() {
            self.cerradas.extend(ambito);
        }
        Ok(FormaSentencia::Para {
            variable: variable.to_string(),
            inicio,
            fin,
            paso,
            cuerpo: cuerpo?,
        })
    }

    fn regresa(
        &mut self,
        valor: Option<&ast::Expresion>,
        posicion: Posicion,
    ) -> Result<FormaSentencia, Error> {
        match (valor, self.retorno) {
            (None, Tipo::Nada) => Ok(FormaSentencia::Regresa(None)),
            (None, tipo) => Err(Error::nuevo(
                format!("esta función debe regresar un {}", tipo.nombre()),
                posicion,
            )
            .con_ayuda("escribe el valor después de regresa")),
            (Some(valor), Tipo::Nada) => Err(Error::nuevo(
                "esta función no declara que regresa un valor",
                valor.posicion(),
            )
            .con_ayuda("agrega el tipo en la firma, por ejemplo: función nombre() -> Entero:")),
            (Some(valor), tipo) => {
                let posicion_valor = valor.posicion();
                let valor = self.valor(valor)?;
                let valor = convertir(valor, tipo).map_err(|valor| {
                    Error::nuevo(
                        format!(
                            "esta función regresa un {} y aquí regresas un {}",
                            tipo.nombre(),
                            valor.tipo.nombre()
                        ),
                        posicion_valor,
                    )
                })?;
                Ok(FormaSentencia::Regresa(Some(valor)))
            }
        }
    }

    fn condicion(&mut self, expresion: &ast::Expresion) -> Result<ir::Expresion, Error> {
        let valor = self.valor(expresion)?;
        if valor.tipo != Tipo::Booleano {
            return Err(Error::nuevo(
                format!(
                    "una condición debe ser Booleano y esta es {}",
                    valor.tipo.nombre()
                ),
                expresion.posicion(),
            )
            .con_ayuda("compara el valor, por ejemplo: x != 0"));
        }
        Ok(valor)
    }

    /// Una expresión que tiene que producir un valor: no puede ser una llamada a una
    /// función que no regresa nada.
    fn valor(&mut self, expresion: &ast::Expresion) -> Result<ir::Expresion, Error> {
        let resultado = self.expresion(expresion)?;
        if resultado.tipo == Tipo::Nada {
            let mensaje = match expresion {
                ast::Expresion::Llamada { nombre, .. } => {
                    format!("la función '{nombre}' no regresa ningún valor")
                }
                _ => "esta expresión no tiene valor".to_string(),
            };
            return Err(Error::nuevo(mensaje, expresion.posicion()));
        }
        Ok(resultado)
    }

    fn expresion(&mut self, expresion: &ast::Expresion) -> Result<ir::Expresion, Error> {
        let (tipo, forma) = match expresion {
            ast::Expresion::Entero { valor, .. } => (Tipo::Entero, FormaExpresion::Entero(*valor)),
            ast::Expresion::Decimal { valor, .. } => {
                (Tipo::Decimal, FormaExpresion::Decimal(*valor))
            }
            ast::Expresion::Booleano { valor, .. } => {
                (Tipo::Booleano, FormaExpresion::Booleano(*valor))
            }
            ast::Expresion::Texto { partes, .. } => {
                let partes = partes
                    .iter()
                    .map(|parte| match parte {
                        ast::ParteTexto::Literal(texto) => Ok(Parte::Literal(texto.clone())),
                        ast::ParteTexto::Expresion(dentro) => {
                            self.valor(dentro).map(Parte::Expresion)
                        }
                    })
                    .collect::<Result<_, Error>>()?;
                (Tipo::Texto, FormaExpresion::Texto(partes))
            }
            ast::Expresion::Variable { nombre, posicion } => match self.buscar(nombre) {
                Some(tipo) => (tipo, FormaExpresion::Variable(nombre.clone())),
                None => return Err(self.variable_desconocida(nombre, *posicion)),
            },
            ast::Expresion::Llamada {
                nombre,
                argumentos,
                posicion,
            } => {
                return self.llamada(nombre, argumentos, *posicion);
            }
            ast::Expresion::Unaria {
                operador,
                operando,
                posicion,
            } => {
                let operando = self.valor(operando)?;
                let tipo = match (operador, operando.tipo) {
                    (OperadorUnario::Negativo, tipo) if tipo.es_numero() => tipo,
                    (OperadorUnario::No, Tipo::Booleano) => Tipo::Booleano,
                    (OperadorUnario::Negativo, tipo) => {
                        return Err(Error::nuevo(
                            format!("no puedo cambiar el signo de un {}", tipo.nombre()),
                            *posicion,
                        ));
                    }
                    (OperadorUnario::No, tipo) => {
                        return Err(Error::nuevo(
                            format!("no solo se usa con Booleanos y esto es {}", tipo.nombre()),
                            *posicion,
                        ));
                    }
                };
                (
                    tipo,
                    FormaExpresion::Unaria {
                        operador: *operador,
                        operando: Box::new(operando),
                    },
                )
            }
            ast::Expresion::Binaria {
                operador,
                izquierda,
                derecha,
                posicion,
            } => {
                let izquierda = self.valor(izquierda)?;
                let derecha = self.valor(derecha)?;
                return binaria(*operador, izquierda, derecha, *posicion);
            }
        };
        Ok(ir::Expresion { tipo, forma })
    }

    fn llamada(
        &mut self,
        nombre: &str,
        argumentos: &[ast::Expresion],
        posicion: Posicion,
    ) -> Result<ir::Expresion, Error> {
        let mut valores = Vec::new();
        for argumento in argumentos {
            valores.push(self.valor(argumento)?);
        }
        let un_argumento = |valores: Vec<ir::Expresion>| -> Result<ir::Expresion, Error> {
            let cantidad = valores.len();
            valores
                .into_iter()
                .next()
                .filter(|_| cantidad == 1)
                .ok_or_else(|| {
                    Error::nuevo(
                        format!("{nombre} recibe 1 argumento y le diste {cantidad}"),
                        posicion,
                    )
                })
        };

        let (tipo, forma) = match nombre {
            "imprimir" => (Tipo::Nada, FormaExpresion::Imprimir(valores)),
            "texto" => (
                Tipo::Texto,
                FormaExpresion::ATexto(Box::new(un_argumento(valores)?)),
            ),
            "entero" => {
                let valor = un_argumento(valores)?;
                match valor.tipo {
                    Tipo::Entero => return Ok(valor),
                    Tipo::Decimal => (Tipo::Entero, FormaExpresion::AEntero(Box::new(valor))),
                    otro => {
                        return Err(Error::nuevo(
                            format!(
                                "todavía no se puede convertir un {} a Entero",
                                otro.nombre()
                            ),
                            posicion,
                        ));
                    }
                }
            }
            "decimal" => {
                let valor = un_argumento(valores)?;
                if !valor.tipo.es_numero() {
                    return Err(Error::nuevo(
                        format!("no puedo convertir un {} a Decimal", valor.tipo.nombre()),
                        posicion,
                    ));
                }
                return Ok(a_decimal(valor));
            }
            "longitud" => {
                let valor = un_argumento(valores)?;
                if valor.tipo != Tipo::Texto {
                    return Err(Error::nuevo(
                        format!(
                            "longitud recibe un Texto y le diste un {}",
                            valor.tipo.nombre()
                        ),
                        posicion,
                    ));
                }
                (Tipo::Entero, FormaExpresion::Longitud(Box::new(valor)))
            }
            "rango" => {
                return Err(
                    Error::nuevo("rango solo se puede usar en un para", posicion)
                        .con_ayuda("por ejemplo: para i en rango(10):"),
                );
            }
            _ => {
                let Some(firma) = self.firmas.get(nombre) else {
                    return Err(Error::nuevo(
                        format!("no existe la función '{nombre}'"),
                        posicion,
                    ));
                };
                if valores.len() != firma.parametros.len() {
                    return Err(Error::nuevo(
                        format!(
                            "'{nombre}' recibe {} argumento{} y le diste {}",
                            firma.parametros.len(),
                            if firma.parametros.len() == 1 { "" } else { "s" },
                            valores.len()
                        ),
                        posicion,
                    ));
                }
                let mut convertidos = Vec::new();
                for ((valor, argumento), (parametro, tipo)) in
                    valores.into_iter().zip(argumentos).zip(&firma.parametros)
                {
                    let valor = convertir(valor, *tipo).map_err(|valor| {
                        Error::nuevo(
                            format!(
                                "el parámetro '{parametro}' de '{nombre}' es {} y le diste un {}",
                                tipo.nombre(),
                                valor.tipo.nombre()
                            ),
                            argumento.posicion(),
                        )
                    })?;
                    convertidos.push(valor);
                }
                (
                    firma.retorno,
                    FormaExpresion::Llamada {
                        nombre: nombre.to_string(),
                        argumentos: convertidos,
                    },
                )
            }
        };
        Ok(ir::Expresion { tipo, forma })
    }

    fn buscar(&self, nombre: &str) -> Option<Tipo> {
        self.ambitos
            .iter()
            .rev()
            .find_map(|ambito| ambito.get(nombre).copied())
    }

    fn declarar(&mut self, nombre: &str, tipo: Tipo) {
        if let Some(ambito) = self.ambitos.last_mut() {
            ambito.insert(nombre.to_string(), tipo);
        }
    }

    fn variable_desconocida(&self, nombre: &str, posicion: Posicion) -> Error {
        if let Some(tipo) = self.cerradas.get(nombre) {
            let inicial = match tipo {
                Tipo::Decimal => "0.0",
                Tipo::Texto => "\"\"",
                Tipo::Booleano => "falso",
                _ => "0",
            };
            Error::nuevo(
                format!("la variable '{nombre}' solo existe dentro del bloque donde se creó"),
                posicion,
            )
            .con_ayuda(format!(
                "créala antes del bloque, por ejemplo {nombre} = {inicial}, y cámbiala dentro"
            ))
        } else if self.firmas.contains_key(nombre) || INTEGRADAS.contains(&nombre) {
            Error::nuevo(
                format!("'{nombre}' es una función, no una variable"),
                posicion,
            )
            .con_ayuda(format!("para llamarla escribe {nombre}(...)"))
        } else {
            Error::nuevo(format!("no existe la variable '{nombre}'"), posicion)
        }
    }
}

fn tipo_escrito(tipo: &ast::TipoEscrito) -> Result<Tipo, Error> {
    match tipo.nombre.as_str() {
        "Entero" => Ok(Tipo::Entero),
        "Decimal" => Ok(Tipo::Decimal),
        "Texto" => Ok(Tipo::Texto),
        "Booleano" => Ok(Tipo::Booleano),
        otro => Err(
            Error::nuevo(format!("no conozco el tipo '{otro}'"), tipo.posicion)
                .con_ayuda("los tipos disponibles son Entero, Decimal, Texto y Booleano"),
        ),
    }
}

/// Convierte un valor al tipo esperado cuando la conversión es segura (de `Entero` a
/// `Decimal`). Si los tipos no son compatibles, devuelve el valor sin cambios como error.
fn convertir(valor: ir::Expresion, esperado: Tipo) -> Result<ir::Expresion, ir::Expresion> {
    match (valor.tipo, esperado) {
        (actual, esperado) if actual == esperado => Ok(valor),
        (Tipo::Entero, Tipo::Decimal) => Ok(a_decimal(valor)),
        _ => Err(valor),
    }
}

fn a_decimal(valor: ir::Expresion) -> ir::Expresion {
    match valor.tipo {
        Tipo::Decimal => valor,
        _ => ir::Expresion {
            tipo: Tipo::Decimal,
            forma: FormaExpresion::ADecimal(Box::new(valor)),
        },
    }
}

fn binaria(
    operador: OperadorBinario,
    izquierda: ir::Expresion,
    derecha: ir::Expresion,
    posicion: Posicion,
) -> Result<ir::Expresion, Error> {
    use OperadorBinario as O;
    let (a, b) = (izquierda.tipo, derecha.tipo);
    let ambos_numeros = a.es_numero() && b.es_numero();
    let construir = |tipo: Tipo, izquierda: ir::Expresion, derecha: ir::Expresion| ir::Expresion {
        tipo,
        forma: FormaExpresion::Binaria {
            operador,
            izquierda: Box::new(izquierda),
            derecha: Box::new(derecha),
        },
    };
    // Si uno de los dos es Decimal, el otro se convierte, como en Python.
    let numerica =
        |tipo_resultado_entero: Tipo, izquierda: ir::Expresion, derecha: ir::Expresion| {
            if izquierda.tipo == Tipo::Entero && derecha.tipo == Tipo::Entero {
                construir(tipo_resultado_entero, izquierda, derecha)
            } else {
                let tipo = if tipo_resultado_entero == Tipo::Booleano {
                    Tipo::Booleano
                } else {
                    Tipo::Decimal
                };
                construir(tipo, a_decimal(izquierda), a_decimal(derecha))
            }
        };

    let resultado = match operador {
        O::Suma if a == Tipo::Texto && b == Tipo::Texto => {
            Some(construir(Tipo::Texto, izquierda, derecha))
        }
        O::Suma | O::Resta | O::Multiplicacion | O::DivisionEntera | O::Residuo
            if ambos_numeros =>
        {
            Some(numerica(Tipo::Entero, izquierda, derecha))
        }
        O::Division if ambos_numeros => Some(construir(
            Tipo::Decimal,
            a_decimal(izquierda),
            a_decimal(derecha),
        )),
        _ if operador.es_comparacion() && ambos_numeros => {
            Some(numerica(Tipo::Booleano, izquierda, derecha))
        }
        _ if operador.es_comparacion() && a == Tipo::Texto && b == Tipo::Texto => {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        O::Igual | O::Distinto if a == Tipo::Booleano && b == Tipo::Booleano => {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        O::Y | O::O if a == Tipo::Booleano && b == Tipo::Booleano => {
            Some(construir(Tipo::Booleano, izquierda, derecha))
        }
        _ => None,
    };

    resultado.ok_or_else(|| {
        let mut error = Error::nuevo(
            format!("no puedo usar '{}' con {} y {}", operador.simbolo(), a.nombre(), b.nombre()),
            posicion,
        );
        if operador == O::Suma && (a == Tipo::Texto || b == Tipo::Texto) {
            error = error.con_ayuda("para unir un texto con un número, conviértelo con texto(...) o usa llaves: \"total: {x}\"");
        } else if matches!(operador, O::Y | O::O) {
            error = error.con_ayuda("y y o unen condiciones Booleanas, por ejemplo: x > 0 y x < 10");
        }
        error
    })
}

/// Si cada camino del bloque termina en `regresa`. Es conservadora: un `mientras` nunca
/// cuenta, aunque su condición sea siempre verdadera.
fn siempre_regresa(cuerpo: &[ir::Sentencia]) -> bool {
    cuerpo.iter().any(|sentencia| match &sentencia.forma {
        FormaSentencia::Regresa(_) => true,
        FormaSentencia::Si {
            ramas,
            sino: Some(sino),
        } => ramas.iter().all(|(_, cuerpo)| siempre_regresa(cuerpo)) && siempre_regresa(sino),
        _ => false,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{lexico, sintactico};

    fn revisar_fuente(fuente: &str) -> Result<ir::Programa, Error> {
        revisar(&sintactico::analizar(&lexico::analizar(fuente)?)?)
    }

    fn error(fuente: &str) -> String {
        revisar_fuente(fuente).unwrap_err().mensaje
    }

    fn en_principal(cuerpo: &str) -> String {
        format!("función principal():\n{cuerpo}")
    }

    #[test]
    fn programa_valido() {
        let fuente = "función doble(n: Entero) -> Entero:\n    regresa n * 2\nfunción principal():\n    x = doble(4)\n    imprimir(x)\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn falta_principal() {
        assert_eq!(
            error("función otra():\n    imprimir(\"x\")\n"),
            "el programa no tiene función principal"
        );
    }

    #[test]
    fn principal_con_parametros() {
        assert_eq!(
            error("función principal(a: Entero):\n    imprimir(a)\n"),
            "la función principal no recibe parámetros ni regresa valores"
        );
    }

    #[test]
    fn funcion_repetida() {
        let fuente = "función principal():\n    imprimir(\"a\")\nfunción principal():\n    imprimir(\"b\")\n";
        assert_eq!(error(fuente), "la función 'principal' ya existe");
    }

    #[test]
    fn nombre_de_funcion_integrada() {
        assert_eq!(
            error("función texto():\n    regresa\n"),
            "'texto' ya es una función de Culebra"
        );
    }

    #[test]
    fn tipo_desconocido() {
        assert_eq!(
            error("función f(a: Numero):\n    regresa\n"),
            "no conozco el tipo 'Numero'"
        );
    }

    #[test]
    fn variable_inexistente() {
        assert_eq!(
            error(&en_principal("    imprimir(x)\n")),
            "no existe la variable 'x'"
        );
    }

    #[test]
    fn variable_fuera_de_su_bloque() {
        let cuerpo = "    si verdadero:\n        x = 1\n    imprimir(x)\n";
        assert_eq!(
            error(&en_principal(cuerpo)),
            "la variable 'x' solo existe dentro del bloque donde se creó"
        );
    }

    #[test]
    fn cambiar_el_tipo_de_una_variable() {
        let cuerpo = "    x = 1\n    x = \"uno\"\n";
        assert_eq!(
            error(&en_principal(cuerpo)),
            "la variable 'x' es Entero y le quieres guardar un Texto"
        );
    }

    #[test]
    fn un_entero_cabe_en_un_decimal() {
        assert!(revisar_fuente(&en_principal("    x = 1.5\n    x = 2\n")).is_ok());
    }

    #[test]
    fn suma_de_texto_y_numero() {
        assert_eq!(
            error(&en_principal("    x = \"a\" + 1\n")),
            "no puedo usar '+' con Texto y Entero"
        );
    }

    #[test]
    fn la_division_siempre_da_decimal() {
        let programa = revisar_fuente(&en_principal("    x = 7 / 2\n")).unwrap();
        let FormaSentencia::Declarar { tipo, .. } = &programa.funciones[0].cuerpo[0].forma else {
            panic!("debería declarar x");
        };
        assert_eq!(*tipo, Tipo::Decimal);
    }

    #[test]
    fn condicion_que_no_es_booleana() {
        assert_eq!(
            error(&en_principal("    si 1:\n        imprimir(1)\n")),
            "una condición debe ser Booleano y esta es Entero"
        );
    }

    #[test]
    fn romper_fuera_de_un_ciclo() {
        assert_eq!(
            error(&en_principal("    romper\n")),
            "romper solo se puede usar dentro de un mientras o un para"
        );
    }

    #[test]
    fn falta_regresa_en_un_camino() {
        let fuente = "función signo(n: Entero) -> Entero:\n    si n > 0:\n        regresa 1\nfunción principal():\n    imprimir(signo(1))\n";
        assert_eq!(
            error(fuente),
            "la función 'signo' no regresa un Entero en todos los caminos"
        );
    }

    #[test]
    fn si_con_sino_que_regresan_ambos_es_valido() {
        let fuente = "función signo(n: Entero) -> Entero:\n    si n > 0:\n        regresa 1\n    sino:\n        regresa -1\nfunción principal():\n    imprimir(signo(1))\n";
        assert!(revisar_fuente(fuente).is_ok());
    }

    #[test]
    fn usar_una_funcion_sin_valor() {
        let fuente =
            "función saludar():\n    imprimir(\"hola\")\nfunción principal():\n    x = saludar()\n";
        assert_eq!(
            error(fuente),
            "la función 'saludar' no regresa ningún valor"
        );
    }

    #[test]
    fn argumentos_de_mas() {
        let fuente = "función f(a: Entero):\n    imprimir(a)\nfunción principal():\n    f(1, 2)\n";
        assert_eq!(error(fuente), "'f' recibe 1 argumento y le diste 2");
    }

    #[test]
    fn argumento_de_otro_tipo() {
        let fuente =
            "función f(a: Entero):\n    imprimir(a)\nfunción principal():\n    f(\"uno\")\n";
        assert_eq!(
            error(fuente),
            "el parámetro 'a' de 'f' es Entero y le diste un Texto"
        );
    }

    #[test]
    fn valor_suelto() {
        assert_eq!(error(&en_principal("    1 + 2\n")), "este valor no se usa");
    }

    #[test]
    fn rango_fuera_de_para() {
        assert_eq!(
            error(&en_principal("    x = rango(3)\n")),
            "rango solo se puede usar en un para"
        );
    }

    #[test]
    fn asignacion_compuesta_sin_variable() {
        assert_eq!(
            error(&en_principal("    total += 1\n")),
            "la variable 'total' no existe todavía"
        );
    }
}
