set(TEST_SOURCES
  ffi_recorder_test.cc
  test_encoding.cc
  test_target_url.cc
  test_sdk_ready.cc
  plugin_deps_test.cc
  theme_scan_test.cc
  test_theme_class_remapper.cc
  mep_router_test.cc
  mep_server_test.cc
  auth_test.cc
  star_parser_test.cc
  rpc_test.cc
  ipc_framing_test.cc
  cdp_connector_test.cc
  plugin_manager_test.cc
  plugin_manager_test_stubs.cc
  release_updater_test.cc
  store_catalog_test.cc
  store_github_test.cc
  store_state_test.cc
  http_limits_test.cc
  ${CMAKE_SOURCE_DIR}/src/bindings/store_catalog.cc
  ${CMAKE_SOURCE_DIR}/src/bindings/store_github.cc
  ${CMAKE_SOURCE_DIR}/src/bindings/store_state.cc
  ${CMAKE_SOURCE_DIR}/src/system/http.cc
  ${CMAKE_SOURCE_DIR}/src/engine/auth.cc
  ${CMAKE_SOURCE_DIR}/src/engine/update_release.cc
  ${CMAKE_SOURCE_DIR}/src/system/crypto.cc
  ${CMAKE_SOURCE_DIR}/src/util/zip.cc
  ${CMAKE_SOURCE_DIR}/src/engine/plugin_manager.cc
  ${CMAKE_SOURCE_DIR}/src/engine/star_parser.cc
  test_vfs_access.cc
  test_ffi_access.cc
  ${CMAKE_SOURCE_DIR}/src/engine/target_url.cc
  ${CMAKE_SOURCE_DIR}/src/mep/sdk_ready_bus.cc
  ${CMAKE_SOURCE_DIR}/src/engine/plugin_deps.cc
  ${CMAKE_SOURCE_DIR}/src/engine/theme_class_remapper.cc
  ${CMAKE_SOURCE_DIR}/src/bindings/css_parser.cc
  ${CMAKE_SOURCE_DIR}/src/lua_host/rpc.cc
  ${CMAKE_SOURCE_DIR}/src/mep/ffi_recorder.cc
  ${CMAKE_SOURCE_DIR}/src/mep/mep_message.cc
  ${CMAKE_SOURCE_DIR}/src/mep/mep_router.cc
  ${CMAKE_SOURCE_DIR}/src/mep/mep_server.cc
  ${CMAKE_SOURCE_DIR}/src/util/cmdline_parser.cc
  ${CMAKE_SOURCE_DIR}/src/engine/vfs_access.cc
  ${CMAKE_SOURCE_DIR}/src/engine/ffi_access.cc
  ${CMAKE_SOURCE_DIR}/src/util/semver.cc
)

if(WIN32)
  list(APPEND TEST_SOURCES
    ${CMAKE_SOURCE_DIR}/src/engine/cdp_connector.cc
    ${CMAKE_SOURCE_DIR}/src/engine/cdp_api.cc
    ${CMAKE_SOURCE_DIR}/src/engine/thread_pool.cc
  )
endif()

file(GLOB RUST_PARITY_TEST_SOURCES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/rust_parity_*_test.cc")
list(APPEND TEST_SOURCES ${RUST_PARITY_TEST_SOURCES})

find_package(Threads REQUIRED)

add_executable(millennium_cpp_tests ${TEST_SOURCES})
target_compile_features(millennium_cpp_tests PRIVATE cxx_std_23)
target_compile_definitions(millennium_cpp_tests PRIVATE MILLENNIUM_VERSION="test")

# Keep the test-only logger stub ahead of the real logger header.
target_include_directories(millennium_cpp_tests BEFORE PRIVATE
  ${CMAKE_CURRENT_SOURCE_DIR}/stubs
)

target_include_directories(millennium_cpp_tests PRIVATE
  ${CMAKE_SOURCE_DIR}/src
  ${CMAKE_SOURCE_DIR}/src/include
  ${CMAKE_SOURCE_DIR}/src/lua_host/include
  ${luajit_BINARY_DIR}
  ${luajit_SOURCE_DIR}/src
)

target_link_libraries(millennium_cpp_tests PRIVATE Catch2::Catch2WithMain libcurl minizip nlohmann_json::nlohmann_json Threads::Threads luajit::lib)

if(TARGET m_native)
  target_link_libraries(millennium_cpp_tests PRIVATE m_native)
endif()

if(WIN32)
  target_compile_definitions(millennium_cpp_tests PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN _WIN32_WINNT=0x0A00)
  target_link_libraries(millennium_cpp_tests PRIVATE bcrypt crypt32 advapi32 ws2_32)
else()
  target_compile_definitions(millennium_cpp_tests PRIVATE _GNU_SOURCE)
  find_package(OpenSSL REQUIRED)
  target_link_libraries(millennium_cpp_tests PRIVATE OpenSSL::Crypto)
endif()

include(Catch)
# Catch2 3.5 exits nonzero when the single discovered case is entirely skipped.
catch_discover_tests(millennium_cpp_tests PROPERTIES SKIP_REGULAR_EXPRESSION "test cases: 1 . 1 skipped")

add_subdirectory(cdp_shutdown)
add_subdirectory(config_batch)

if(UNIX)
  add_subdirectory(posix_lifecycle)
  add_subdirectory(logger_concurrency)
  add_subdirectory(child_shutdown)
endif()

if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  find_package(Threads REQUIRED)
  add_executable(millennium_loopback_test
    test_loopback_ipc.cc
    ${CMAKE_SOURCE_DIR}/src/instrumentation/internal/loopback_ipc.cc
    ${CMAKE_SOURCE_DIR}/src/instrumentation/internal/patch_registry.cc
    ${CMAKE_SOURCE_DIR}/src/mep/patch_stream_recorder.cc
    ${CMAKE_SOURCE_DIR}/src/system/logger.cc
    ${CMAKE_SOURCE_DIR}/src/engine/cmdline_api.cc
  )
  target_compile_features(millennium_loopback_test PRIVATE cxx_std_23)
  target_compile_definitions(millennium_loopback_test PRIVATE GIT_COMMIT_HASH="test" MILLENNIUM_VERSION="test")
  target_include_directories(millennium_loopback_test PRIVATE ${CMAKE_SOURCE_DIR}/src/include)
  target_link_libraries(millennium_loopback_test PRIVATE m_native Threads::Threads nlohmann_json::nlohmann_json ${CMAKE_DL_LIBS})
  add_test(NAME loopback_updates COMMAND millennium_loopback_test)
  set_tests_properties(loopback_updates PROPERTIES TIMEOUT 10)
endif()

if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND (MILLENNIUM_LINUX_X64 OR MILLENNIUM_NIX_64BIT))
  add_subdirectory(linux_rt3)
endif()

if(APPLE AND MILLENNIUM_BUILD_MAIN)
  add_executable(millennium_cdp_tests test_cdp_shutdown.cc test_network_hook_session.cc)
  target_compile_features(millennium_cdp_tests PRIVATE cxx_std_23)
  target_include_directories(millennium_cdp_tests PRIVATE ${CMAKE_SOURCE_DIR}/src/include)
  target_link_libraries(millennium_cdp_tests PRIVATE Millennium Catch2::Catch2WithMain nlohmann_json::nlohmann_json)
  add_test(NAME millennium_cdp_tests COMMAND millennium_cdp_tests)
  set_tests_properties(millennium_cdp_tests PROPERTIES TIMEOUT 15)
endif()

if(APPLE AND MILLENNIUM_BUILD_MAIN)
  add_executable(millennium_macos_connector_tests test_macos_cdp_connector.cc)
  target_compile_features(millennium_macos_connector_tests PRIVATE cxx_std_23)
  target_include_directories(millennium_macos_connector_tests PRIVATE ${CMAKE_SOURCE_DIR}/src/include)
  target_link_libraries(millennium_macos_connector_tests PRIVATE Millennium Catch2::Catch2WithMain nlohmann_json::nlohmann_json)
  # Each connector test owns the process-wide socket paths and termination state.
  foreach(test_name IN ITEMS
      "macOS connector exits without a Helper"
      "macOS CDP can connect and stop with a full loopback socket"
      "macOS CDP accepts a new Helper after the previous one exits")
    add_test(NAME "${test_name}" COMMAND millennium_macos_connector_tests "${test_name}")
    set_tests_properties("${test_name}" PROPERTIES TIMEOUT 15)
  endforeach()
endif()

add_executable(sdk_health sdk_health.cc)
target_compile_features(sdk_health PRIVATE cxx_std_23)
target_link_libraries(sdk_health PRIVATE nlohmann_json::nlohmann_json)
