#!/bin/bash
g++ main.cpp asteroid.cpp gate.cpp jumpable.cpp mask.cpp scene.cpp ship.cpp starfield.cpp msl/2d.cpp msl/2d_util.cpp msl/glut_input.cpp msl/sprite.cpp msl/time_util.cpp -o btf -O -Wall -std=c++11 -lGL -lGLU -lglut -lGLEW -lftgl -lSOIL -I/usr/include/freetype2
