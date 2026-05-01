# =============================================================================
# tests/CMakeLists.txt — integration tests, run against nova's headless
# harness from a top-level invocation of this plugin.
# =============================================================================
add_executable(integration integration.cpp)
target_link_libraries(integration
    PRIVATE
        my-plugin
        nova::testing
)
add_test(NAME integration COMMAND integration)
