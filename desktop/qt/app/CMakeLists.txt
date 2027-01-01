# SPDX-License-Identifier: GPL-3.0-or-later
# The window, its pages, and the classes that connect them to core and service. It is a library, so
# that the tests open the same window as the program.
file(GLOB qml_files RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" CONFIGURE_DEPENDS *.qml)
file(GLOB sources CONFIGURE_DEPENDS *.cpp *.h)
list(REMOVE_ITEM sources "${CMAKE_CURRENT_SOURCE_DIR}/main.cpp")
qt_add_library(krtek-app STATIC)
qt_add_qml_module(krtek-app URI Krtek.App
    OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/Krtek/App"
    IMPORT_PATH "${CMAKE_BINARY_DIR}"
    DEPENDENCIES QtQuick
    IMPORTS Krtek.Ui
    SOURCES ${sources}
    QML_FILES ${qml_files})
krtek_run_moc_for_new_files(krtek-app)
target_include_directories(krtek-app INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(krtek-app PUBLIC krtek-core krtek-service krtek-ui krtek-uiplugin Qt6::DBus
    Qt6::Quick PRIVATE krtek-options ZXing::ZXing)

# How a window gets a name for other programs on Wayland. Qt has no public way.
pkg_get_variable(scanner wayland-scanner wayland_scanner)
pkg_get_variable(protocols wayland-protocols pkgdatadir)
set(protocol xdg-foreign-unstable-v2)
set(protocol_file "${protocols}/unstable/xdg-foreign/${protocol}.xml")
foreach(kind IN ITEMS client-header private-code)
    set(result "${CMAKE_CURRENT_BINARY_DIR}/wayland/${protocol}-client.h")
    if(kind STREQUAL "private-code")
        set(result "${CMAKE_CURRENT_BINARY_DIR}/wayland/${protocol}.c")
    endif()
    add_custom_command(OUTPUT "${result}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${CMAKE_CURRENT_BINARY_DIR}/wayland"
        COMMAND "${scanner}" ${kind} "${protocol_file}" "${result}"
        DEPENDS "${protocol_file}" VERBATIM)
endforeach()
add_library(krtek-wayland STATIC "${CMAKE_CURRENT_BINARY_DIR}/wayland/${protocol}-client.h"
    "${CMAKE_CURRENT_BINARY_DIR}/wayland/${protocol}.c")
set_target_properties(krtek-wayland PROPERTIES AUTOMOC OFF)
target_include_directories(krtek-wayland PUBLIC "${CMAKE_CURRENT_BINARY_DIR}/wayland")
target_link_libraries(krtek-wayland PUBLIC PkgConfig::WAYLAND_CLIENT)
target_link_libraries(krtek-app PRIVATE krtek-wayland)

# What is new in this version, from where it is written for every release.
qt_add_resources(krtek-app "krtek-changes" PREFIX "/krtek"
    BASE "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn"
    FILES "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/changes.txt")

# On the notifications of the desktop.
set(images "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/assets/images")
qt_add_resources(krtek-app "krtek-notifications" PREFIX "/krtek" BASE "${images}"
    FILES "${images}/icon-notification.png")

# The mole in the tray, and the one with a lock for those who want no colors.
file(GLOB moles CONFIGURE_DEPENDS "${PROJECT_SOURCE_DIR}/assets/tray/*.png")
file(GLOB locks CONFIGURE_DEPENDS "${images}/menubar-icons/linux/lock-*_white*.png"
    "${images}/menubar-icons/linux/lock-placeholder.png")
if(NOT moles OR NOT locks)
    message(FATAL_ERROR "The icons for the tray are missing")
endif()
qt_add_resources(krtek-app "krtek-moles" PREFIX "/krtek/tray" BASE "${PROJECT_SOURCE_DIR}/assets/tray"
    FILES ${moles})
qt_add_resources(krtek-app "krtek-locks" PREFIX "/krtek/tray" BASE "${images}/menubar-icons/linux"
    FILES ${locks})

krtek_add_executable(krtek-gui main.cpp)
target_link_libraries(krtek-gui PRIVATE krtek-app krtek-appplugin)
install(TARGETS krtek-gui RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}")

# How the desktop finds the app. The names are those of the Electron app, which links for the start with
# the system point to.
set(app_id io.github.alexindigo.krtek)
install(FILES "${PROJECT_SOURCE_DIR}/assets/${app_id}.desktop"
    DESTINATION "${CMAKE_INSTALL_DATADIR}/applications")
foreach(size IN ITEMS 16x16 32x32 48x48 64x64 128x128 256x256 512x512)
    install(FILES "${KRTEK_REPOSITORY}/dist-assets/linux/icons/${size}.png"
        DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/${size}/apps" RENAME "${app_id}.png")
endforeach()
