#!/bin/sh
# Comprueba de tipos, desde Linux, la parte de Windows del navegador de la clase.
# Necesita una vez:  rustup target add x86_64-pc-windows-msvc
# No ejecuta nada de Windows: solo dice si el código compila contra WebView2.
set -e
cd "$(dirname "$0")"
exec cargo check --target x86_64-pc-windows-msvc "$@"
