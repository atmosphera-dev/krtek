# SPDX-License-Identifier: GPL-3.0-or-later
# Theme and controls. Knows neither the app nor the service.
file(GLOB qml_files RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" CONFIGURE_DEPENDS *.qml)
file(GLOB sources CONFIGURE_DEPENDS *.cpp *.h)
set_source_files_properties(Theme.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)
qt_add_library(krtek-ui STATIC)
qt_add_qml_module(krtek-ui URI Krtek.Ui
    OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/Krtek/Ui"
    DEPENDENCIES QtQuick
    SOURCES ${sources}
    QML_FILES ${qml_files})
target_include_directories(krtek-ui PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(krtek-ui PUBLIC krtek-core Qt6::Quick PRIVATE krtek-options)
