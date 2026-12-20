# Culebra para Visual Studio Code

Colores para los archivos `.clb` y, con `culebra lsp`:

- los errores del compilador marcados mientras escribes, también los de un módulo importado;
- formato con el de `culebra formatear` (Formatear documento, o al guardar con `editor.formatOnSave`);
- ir a la definición de una función, estructura, enumeración o módulo, aunque esté en otro archivo;
- la firma de una función al pasar el cursor, también las de la biblioteca estándar;
- completado de nombres, y de las funciones de un módulo después del punto.

## Instalar

Necesitas `culebra` en el PATH (ver el README del proyecto). Cada release de GitHub trae el archivo `culebra-<versión>.vsix`; instálalo con `code --install-extension culebra-1.0.0.vsix`.

Para empaquetarla tú, desde esta carpeta:

```
npm install
npm run empaquetar
code --install-extension culebra-1.0.0.vsix
```

Si `culebra` no está en el PATH, pon su ruta en la opción `culebra.ruta`.
