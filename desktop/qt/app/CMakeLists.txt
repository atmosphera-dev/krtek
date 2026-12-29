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

# What is new in this version, from where it is written for every release.
qt_add_resources(krtek-app "krtek-changes" PREFIX "/krtek"
    BASE "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn"
    FILES "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/changes.txt")

# On the notifications of the desktop.
set(images "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/assets/images")
qt_add_resources(krtek-app "krtek-notifications" PREFIX "/krtek" BASE "${images}"
    FILES "${images}/icon-notification.png")

# The lock in the tray, in all its colors and on the way from open to closed.
set(tray "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/assets/images/menubar-icons/linux")
file(GLOB tray_icons CONFIGURE_DEPENDS "${tray}/*.png")
if(NOT tray_icons)
    message(FATAL_ERROR "No icons in ${tray}")
endif()
qt_add_resources(krtek-app "krtek-tray" PREFIX "/krtek/tray" BASE "${tray}" FILES ${tray_icons})

krtek_add_executable(krtek-gui main.cpp)
target_link_libraries(krtek-gui PRIVATE krtek-app krtek-appplugin)
install(TARGETS krtek-gui RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}")
