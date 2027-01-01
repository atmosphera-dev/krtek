# SPDX-License-Identifier: GPL-3.0-or-later
cmake_minimum_required(VERSION 3.28)
project(KrtekDesktop LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
# No source file is a C++ module, so don't scan each one for imports.
set(CMAKE_CXX_SCAN_FOR_MODULES OFF)
include(CTest)
include(GNUInstallDirs)
include(cmake/product-version.cmake)

set(KRTEK_SANITIZE "" CACHE STRING "Sanitizers to build with: address (with UBSan) or empty")
find_package(Qt6 6.8 REQUIRED COMPONENTS Core DBus Gui Quick Svg Protobuf
    ProtobufWellKnownTypes Grpc)
find_package(ZXing REQUIRED)
find_package(PkgConfig REQUIRED)
pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
pkg_check_modules(WAYLAND_SCANNER REQUIRED wayland-scanner)
pkg_check_modules(WAYLAND_PROTOCOLS REQUIRED wayland-protocols)
qt_standard_project_setup(REQUIRES 6.8)

# How our own code is compiled. The code that Qt generates from the protos doesn't link this.
add_library(krtek-options INTERFACE)
target_compile_options(krtek-options INTERFACE -Wall -Wextra -Werror)
if(KRTEK_SANITIZE STREQUAL "address")
    target_compile_options(krtek-options INTERFACE
        -fsanitize=address,undefined -fno-omit-frame-pointer)
    target_link_options(krtek-options INTERFACE -fsanitize=address,undefined)
elseif(NOT KRTEK_SANITIZE STREQUAL "")
    message(FATAL_ERROR "KRTEK_SANITIZE must be address or empty")
endif()

# The modules of this project are static and linked by name. Qt would search all QML for more.
function(krtek_add_executable name)
    qt_add_executable(${name} ${ARGN})
    set_target_properties(${name} PROPERTIES QT_QML_MODULE_NO_IMPORT_SCAN TRUE)
    target_link_libraries(${name} PRIVATE krtek-options)
endfunction()

# CMake runs moc again when a file has changed that it already knew, but not for a new file. So this
# removes the mark of the last run when the list of files is another one.
function(krtek_run_moc_for_new_files target)
    get_target_property(sources ${target} SOURCES)
    set(list "${CMAKE_CURRENT_BINARY_DIR}/${target}-sources.txt")
    set(before "")
    if(EXISTS "${list}")
        file(READ "${list}" before)
    endif()
    if(NOT before STREQUAL "${sources}")
        file(WRITE "${list}" "${sources}")
        file(REMOVE "${CMAKE_CURRENT_BINARY_DIR}/${target}_autogen/timestamp")
    endif()
endfunction()

get_filename_component(KRTEK_REPOSITORY "${PROJECT_SOURCE_DIR}/../.." ABSOLUTE)

add_subdirectory(core)
add_subdirectory(service)
add_subdirectory(ui)
add_subdirectory(app)
if(BUILD_TESTING)
    add_subdirectory(tests)
endif()
