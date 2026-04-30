cmake_minimum_required(VERSION 3.24)

# =============================================================================
# Identity
# -----------------------------------------------------------------------------
# Plugin id == package name == folder name. Derived once here, propagated
# everywhere via the generated `nova_plugin_id.h`. Do not type the id as a
# string literal anywhere else in the crate.
# =============================================================================
get_filename_component(NOVA_PLUGIN_ID "${CMAKE_CURRENT_SOURCE_DIR}" NAME)
project(${NOVA_PLUGIN_ID} VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD          20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS        OFF)

# -----------------------------------------------------------------------------
# nova framework — pulled via FetchContent, find_package, or whatever the
# host's superproject configures. The host ALWAYS calls `add_subdirectory`
# on this plugin from a context where `nova::framework` already exists.
# -----------------------------------------------------------------------------
if(NOT TARGET nova::framework)
    find_package(nova CONFIG REQUIRED)
endif()

# -----------------------------------------------------------------------------
# Generate the id header. Anything that wants to know the plugin id includes
# `<nova_plugin_id.h>` and reads `NOVA_PLUGIN_ID` from it. The macro
# `NOVA_PLUGIN(...)` in `plugin.cpp` consumes this.
# -----------------------------------------------------------------------------
configure_file(
    ${nova_FRAMEWORK_DIR}/cmake/templates/nova_plugin_id.h.in
    ${CMAKE_CURRENT_BINARY_DIR}/generated/nova_plugin_id.h
    @ONLY
)

# -----------------------------------------------------------------------------
# Sources. Each extension folder contributes one (or more) .cpp files. Adding
# a new extension means adding files to the glob target — the GLOB CONFIGURE_
# DEPENDS form re-runs cmake on changes. Keep the per-folder structure.
# -----------------------------------------------------------------------------
file(GLOB_RECURSE NOVA_PLUGIN_SOURCES CONFIGURE_DEPENDS
    src/*.cpp
    src/*.hpp
)

add_library(${PROJECT_NAME} STATIC ${NOVA_PLUGIN_SOURCES})
add_library(nova::plugin::${PROJECT_NAME} ALIAS ${PROJECT_NAME})

target_include_directories(${PROJECT_NAME}
    PRIVATE
        src
        ${CMAKE_CURRENT_BINARY_DIR}/generated
)

target_link_libraries(${PROJECT_NAME}
    PUBLIC  nova::framework
)

# Pull in the `widgets` extension's Skia dep only if the folder is present.
if(EXISTS ${CMAKE_CURRENT_SOURCE_DIR}/src/extensions/widgets)
    target_link_libraries(${PROJECT_NAME} PRIVATE nova::skia)
    target_compile_definitions(${PROJECT_NAME} PRIVATE NOVA_PLUGIN_HAS_WIDGETS=1)
endif()

# -----------------------------------------------------------------------------
# nova plugin metadata. Read at host-build time by `nova plugin scan`.
# -----------------------------------------------------------------------------
nova_plugin_register(${PROJECT_NAME}
    ENGINE_VERSION    "^0.1"
    ABI               1
    PLATFORMS         linux macos windows
    PERMISSION_INDEX  permissions/default.toml
    PERMISSION_SETS   permissions/default.toml permissions/allow-all.toml
    ASSETS_THEMES     assets/themes
    ASSETS_ICONS      assets/icons
)

# -----------------------------------------------------------------------------
# Tests. Built only when the plugin is the top-level project.
# -----------------------------------------------------------------------------
if(PROJECT_IS_TOP_LEVEL)
    enable_testing()
    add_subdirectory(tests)
endif()
