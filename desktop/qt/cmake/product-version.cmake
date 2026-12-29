# SPDX-License-Identifier: GPL-3.0-or-later
# The version of the app, by the same rule as mullvad-version/build.rs: the released version, and
# "-dev-<commit>" behind it unless its tag is checked out. App and service compare theirs.
set(KRTEK_PRODUCT_VERSION "" CACHE STRING "Version of the app, if not that of this checkout")

function(krtek_git repository output)
    execute_process(COMMAND git ${ARGN} WORKING_DIRECTORY "${repository}"
        OUTPUT_VARIABLE answer ERROR_QUIET OUTPUT_STRIP_TRAILING_WHITESPACE RESULT_VARIABLE status)
    if(NOT status STREQUAL "0")
        set(answer "")
    endif()
    set(${output} "${answer}" PARENT_SCOPE)
endfunction()

function(krtek_product_version repository output)
    file(STRINGS "${repository}/dist-assets/desktop-product-version.txt" version LIMIT_COUNT 1)
    krtek_git("${repository}" head rev-parse --quiet --verify "HEAD^{commit}")
    krtek_git("${repository}" released rev-parse --quiet --verify "refs/tags/${version}^{commit}")
    if(NOT head STREQUAL "" AND NOT head STREQUAL released)
        string(SUBSTRING "${head}" 0 6 commit)
        string(APPEND version "-dev-${commit}")
    endif()
    set(${output} "${version}" PARENT_SCOPE)
endfunction()

# The files and folders that change with the version: when another commit is checked out, and when a tag
# comes or goes. A tag is a file in the folder of the tags, or a line in packed-refs.
function(krtek_product_version_files repository output)
    set(files "${repository}/dist-assets/desktop-product-version.txt")
    foreach(name IN ITEMS HEAD logs/HEAD refs/tags packed-refs)
        krtek_git("${repository}" file rev-parse --path-format=absolute --git-path ${name})
        if(NOT file STREQUAL "" AND EXISTS "${file}")
            list(APPEND files "${file}")
        endif()
    endforeach()
    set(${output} "${files}" PARENT_SCOPE)
endfunction()

# Configure again when the version can be another one.
function(krtek_watch_product_version repository)
    krtek_product_version_files("${repository}" files)
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${files})
endfunction()
