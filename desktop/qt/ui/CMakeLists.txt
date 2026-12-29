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
target_link_libraries(krtek-ui PUBLIC krtek-core Qt6::Quick PRIVATE Qt6::Svg krtek-options)

# Fonts, icons and pictures, from where the Electron app has them.
set(assets "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/assets")
function(krtek_add_assets name folder) # <name in the program> <folder of the assets> <files...>
    list(TRANSFORM ARGN PREPEND "${assets}/${folder}/")
    file(GLOB files CONFIGURE_DEPENDS ${ARGN})
    if(NOT files)
        message(FATAL_ERROR "No files in ${assets}/${folder}")
    endif()
    qt_add_resources(krtek-ui "krtek-${name}" PREFIX "/krtek/${name}" BASE "${assets}/${folder}"
        FILES ${files})
endfunction()
krtek_add_assets(fonts fonts Fraunces.ttf OpenSans-*.ttf NotoSans*.ttf)
# Qt takes only the regular weight out of a variable font, unless every text fixes the axis, and then a part of
# a text can't be bold. So the body font is here once for each weight, see scripts/make-fonts.
file(GLOB weights CONFIGURE_DEPENDS fonts/*.ttf)
qt_add_resources(krtek-ui krtek-weights PREFIX /krtek/fonts BASE fonts FILES ${weights})
krtek_add_assets(icons icons *.svg material/*.svg)
krtek_add_assets(images images spinner.svg positive.svg negative.svg icon-language.svg
    daita-off-illustration.svg daita-on-illustration.svg multihop-illustration.svg)
krtek_add_assets(mascot images/mascot *.webp)
