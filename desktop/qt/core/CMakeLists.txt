# SPDX-License-Identifier: GPL-3.0-or-later
# All decisions and texts. Knows neither the service nor a window.
file(GLOB_RECURSE sources CONFIGURE_DEPENDS *.cpp *.h)
qt_add_library(krtek-core STATIC ${sources})
krtek_run_moc_for_new_files(krtek-core)
target_include_directories(krtek-core PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(krtek-core PUBLIC Qt6::Core PRIVATE krtek-options)

set(version "${KRTEK_PRODUCT_VERSION}")
if(version STREQUAL "")
    krtek_product_version("${KRTEK_REPOSITORY}" version)
    krtek_watch_product_version("${KRTEK_REPOSITORY}")
endif()
message(STATUS "Krtek ${version}")
set(KRTEK_VERSION "${version}" PARENT_SCOPE)
set_property(SOURCE app-info.cpp APPEND PROPERTY COMPILE_DEFINITIONS
    "KRTEK_PRODUCT_VERSION=\"${version}\"")

# The translations, compressed, from where the texts are kept.
set(locales "${KRTEK_REPOSITORY}/desktop/packages/mullvad-vpn/locales")
file(GLOB translations CONFIGURE_DEPENDS "${locales}/*/messages.po" "${locales}/*/relay-locations.po")
if(NOT translations)
    message(FATAL_ERROR "No translations in ${locales}")
endif()
qt_add_resources(krtek-core "krtek-locales" PREFIX "/krtek/locales" BASE "${locales}"
    FILES ${translations} OPTIONS --compress-algo zlib --compress 9)

# Those of the texts that only this app has. The app looks here first.
set(own_locales "${PROJECT_SOURCE_DIR}/locales")
file(GLOB own_translations CONFIGURE_DEPENDS "${own_locales}/*/krtek.po")
if(NOT own_translations)
    message(FATAL_ERROR "No translations in ${own_locales}")
endif()
qt_add_resources(krtek-core "krtek-own-locales" PREFIX "/krtek/locales" BASE "${own_locales}"
    FILES ${own_translations} OPTIONS --compress-algo zlib --compress 9)
