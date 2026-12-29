# SPDX-License-Identifier: GPL-3.0-or-later
# The rule of cmake/product-version.cmake, in small repositories made for it.
cmake_minimum_required(VERSION 3.28)
include("${CMAKE_CURRENT_LIST_DIR}/../cmake/product-version.cmake")

set(repository "$ENV{TMPDIR}/repository")
file(WRITE "${repository}/dist-assets/desktop-product-version.txt" "2026.5\n")

function(expect_version situation pattern)
    krtek_product_version("${repository}" version)
    if(NOT version MATCHES "^${pattern}$")
        message(FATAL_ERROR "${situation}: '${version}' is not ${pattern}")
    endif()
endfunction()

function(git)
    execute_process(COMMAND git -c user.name=test -c user.email=test@localhost
        -c commit.gpgsign=false -c tag.gpgsign=false ${ARGN} WORKING_DIRECTORY "${repository}"
        COMMAND_ERROR_IS_FATAL ANY OUTPUT_QUIET)
endfunction()

# Runs git, and expects that one of the watched files is another one afterwards.
function(expect_change)
    krtek_product_version_files("${repository}" files)
    # As if the last change was long ago, since the times of files count in seconds here.
    foreach(file IN LISTS files)
        execute_process(COMMAND touch -d "2001-01-01" "${file}" COMMAND_ERROR_IS_FATAL ANY)
    endforeach()
    git(${ARGN})
    foreach(file IN LISTS files)
        if(EXISTS "${file}")
            file(TIMESTAMP "${file}" time "%Y")
            if(NOT time STREQUAL "2001")
                return()
            endif()
        endif()
    endforeach()
    message(FATAL_ERROR "Nobody notices: git ${ARGN}")
endfunction()

# A folder that is in no repository. The build folder itself is in one.
set(ENV{GIT_CEILING_DIRECTORIES} "$ENV{TMPDIR}")
expect_version("Without git" "2026\\.5")
git(init --quiet)
git(add .)
git(commit --quiet --message first)
expect_version("Between releases" "2026\\.5-dev-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]")
expect_change(tag --annotate 2026.5 --message release)
expect_version("On the release" "2026\\.5")
expect_change(commit --quiet --allow-empty --message second)
expect_version("After the release" "2026\\.5-dev-......")
git(pack-refs --all)
expect_change(tag --delete 2026.5)
expect_change(tag 2026.5)
expect_change(checkout --quiet --detach HEAD~1)
