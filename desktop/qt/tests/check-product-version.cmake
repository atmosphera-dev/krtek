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

# A folder that is in no repository. The build folder itself is in one.
set(ENV{GIT_CEILING_DIRECTORIES} "$ENV{TMPDIR}")
expect_version("Without git" "2026\\.5")
git(init --quiet)
git(add .)
git(commit --quiet --message first)
expect_version("Between releases" "2026\\.5-dev-[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]")
git(tag --annotate 2026.5 --message release)
expect_version("On the release" "2026\\.5")
git(commit --quiet --allow-empty --message second)
expect_version("After the release" "2026\\.5-dev-......")
