cmake_minimum_required(VERSION 3.22)

set(PROJECT_VER "0.1.0")
# Only the components the firmware needs, with what they depend on.
set(COMPONENTS main)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(yoradio)
