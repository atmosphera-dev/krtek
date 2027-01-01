# SPDX-License-Identifier: GPL-3.0-or-later
# Every file tests/<library>/tst_<name> is a test, named <library>-<name>.
find_package(Qt6 6.8 REQUIRED COMPONENTS Network Test QuickTest)
find_package(Python3 3.9 REQUIRED COMPONENTS Interpreter)

# Ends a test that hangs. It says nothing about how fast a test has to be.
set(longest_test 400)
if(KRTEK_SANITIZE)
    set(longest_test 600)
endif()

# Each test has a home, a runtime folder and a session bus of its own, and draws in memory.
function(krtek_add_test name)
    add_test(NAME ${name} COMMAND "${CMAKE_CURRENT_SOURCE_DIR}/test-env" ${ARGN})
    set_tests_properties(${name} PROPERTIES TIMEOUT ${longest_test}
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
endfunction()

# Programs with very much to do. Each of these parts is a test of its own, named <library>-<name>-<part>,
# so that they run at the same time and each has the whole limit. The program knows them as TEST_PARTS.
set(window-page-languages_parts both-connected logged-out out-of-time split-dns
    split-dns-needs-attention tunnel-failed blocked)
set(window-translated-pages_parts ar da de es fa fi fr it ja ko my nb nl pl pt ru sv th tr uk zh-CN
    zh-TW)

function(krtek_add_parts name)
    list(JOIN ${name}_parts " " parts)
    target_compile_definitions(${name} PRIVATE "TEST_PARTS=\"${parts}\"")
    foreach(part IN LISTS ${name}_parts)
        krtek_add_test(${name}-${part} $<TARGET_FILE:${name}>)
        set_property(TEST ${name}-${part} APPEND PROPERTY ENVIRONMENT "KRTEK_TEST_PART=${part}")
    endforeach()
endfunction()

function(krtek_add_cpp_tests folder)
    file(GLOB files CONFIGURE_DEPENDS "${folder}/tst_*.cpp")
    foreach(file IN LISTS files)
        get_filename_component(unit "${file}" NAME_WE)
        string(REPLACE "tst_" "${folder}-" name "${unit}")
        krtek_add_executable(${name} "${file}")
        target_link_libraries(${name} PRIVATE Qt6::Test ${ARGN})
        if(DEFINED ${name}_parts)
            krtek_add_parts(${name})
        else()
            krtek_add_test(${name} $<TARGET_FILE:${name}>)
        endif()
    endforeach()
endfunction()

# What tests of several parts use.
add_library(krtek-test-support STATIC support/fake-service.cpp support/fake-service.h)
target_include_directories(krtek-test-support INTERFACE support)
target_compile_definitions(krtek-test-support
    PRIVATE "FAKE_SERVICE=\"${CMAKE_CURRENT_SOURCE_DIR}/fake-service/fake-service\"")
target_link_libraries(krtek-test-support PUBLIC Qt6::Network PRIVATE krtek-options)

krtek_add_cpp_tests(core krtek-core)
# Names of domains that the tests of the service and of Android read too.
target_compile_definitions(core-split-dns
    PRIVATE "SPLIT_DNS_NAMES=\"${KRTEK_REPOSITORY}/test/fixtures/split_dns_names.json\"")
target_compile_definitions(core-desktop-entry
    PRIVATE "KRTEK_ASSETS=\"${PROJECT_SOURCE_DIR}/assets\"")
krtek_add_cpp_tests(service krtek-service krtek-rpc krtek-test-support)
# Messages that the tests of the service and of Android read too.
target_compile_definitions(service-network-conversions
    PRIVATE "SHARED_TESTDATA=\"${KRTEK_REPOSITORY}/mullvad-management-interface/testdata\"")
krtek_add_cpp_tests(ui krtek-ui krtek-uiplugin)
add_library(krtek-window-test-support STATIC window/app-for-tests.cpp window/app-for-tests.h
    window/session-for-tests.cpp window/session-for-tests.h window/panel-for-tests.cpp
    window/panel-for-tests.h window/bus-peer.h window/installed-app.h
    window/network-app.cpp window/network-app.h window/apps-for-tests.h window/file-portal.h
    window/hearing.cpp window/hearing.h window/keyboard.cpp window/keyboard.h
    window/every-route.cpp window/every-route.h window/window-for-tests.h)
target_include_directories(krtek-window-test-support INTERFACE window)
target_link_libraries(krtek-window-test-support PUBLIC krtek-test-support krtek-app Qt6::Test
    PRIVATE krtek-options)
krtek_add_cpp_tests(window krtek-window-test-support krtek-app krtek-appplugin)
# Starts the program itself.
target_compile_definitions(window-program PRIVATE "KRTEK_GUI=\"$<TARGET_FILE:krtek-gui>\"")
add_dependencies(window-program krtek-gui)
# Draws the QR code that it reads.
target_link_libraries(window-wireguard-pages PRIVATE ZXing::ZXing)

# Needs the installed service, so it is built here and run by hand.
krtek_add_executable(check-real-service real-service/check-real-service.cpp)
target_link_libraries(check-real-service PRIVATE Qt6::Test krtek-service)

krtek_add_executable(krtek-ui-tests ui/main.cpp)
target_link_libraries(krtek-ui-tests PRIVATE Qt6::QuickTest krtek-ui krtek-uiplugin)
file(GLOB files CONFIGURE_DEPENDS ui/tst_*.qml)
foreach(file IN LISTS files)
    get_filename_component(unit "${file}" NAME_WE)
    string(REPLACE "tst_" "ui-" name "${unit}")
    krtek_add_test(${name} $<TARGET_FILE:krtek-ui-tests> -input "${file}")
endforeach()

# For the eye: the controls in all their states. See DEVELOPMENT.md.
krtek_add_executable(krtek-gallery ui/gallery/main.cpp)
target_link_libraries(krtek-gallery PRIVATE krtek-ui krtek-uiplugin)
target_compile_definitions(krtek-gallery PRIVATE
    KRTEK_GALLERY="${CMAKE_CURRENT_SOURCE_DIR}/ui/gallery")
krtek_add_test(gallery "${CMAKE_CURRENT_SOURCE_DIR}/check-gallery" $<TARGET_FILE:krtek-gallery>)

# The pages of the app, each in a scene of the fake service. See DEVELOPMENT.md.
krtek_add_executable(krtek-pictures pictures/main.cpp pictures/account-pictures.cpp
    pictures/account-pictures.h pictures/desktop-pictures.cpp pictures/desktop-pictures.h
    pictures/location-pictures.cpp pictures/location-pictures.h
    pictures/measure.cpp pictures/measure.h pictures/page-picture.h
    pictures/shared-portal.h
    pictures/network-pictures.cpp pictures/network-pictures.h
    pictures/settings-pictures.cpp pictures/settings-pictures.h)
target_link_libraries(krtek-pictures PRIVATE krtek-window-test-support krtek-app krtek-appplugin)

krtek_add_test(program "${CMAKE_CURRENT_SOURCE_DIR}/check-program" $<TARGET_FILE:krtek-gui>
    "${KRTEK_VERSION}")

# Checks of the sources, and of the checks themselves.
krtek_add_test(sources-product-version
    "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/check-product-version.cmake")
foreach(check IN ITEMS qml-is-ui-only texts translations unused-functions)
    set(command "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/check-${check}.py")
    krtek_add_test(sources-${check} ${command} "${PROJECT_SOURCE_DIR}")
    krtek_add_test(sources-${check}-self-test ${command} --self-test)
endforeach()
krtek_add_test(fake-service-self-test "${CMAKE_CURRENT_SOURCE_DIR}/fake-service/self-test")
krtek_add_test(test-env-self-test "${CMAKE_CURRENT_SOURCE_DIR}/check-test-env"
    $<TARGET_FILE:krtek-ui-tests>)
