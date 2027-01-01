add_executable(millennium_config_batch_test config_batch_test.cc ${CMAKE_SOURCE_DIR}/src/system/config.cc)
target_compile_features(millennium_config_batch_test PRIVATE cxx_std_23)
target_include_directories(millennium_config_batch_test BEFORE PRIVATE
  ${CMAKE_CURRENT_SOURCE_DIR}/stubs ${CMAKE_CURRENT_SOURCE_DIR}/../stubs ${CMAKE_SOURCE_DIR}/src/include)
target_link_libraries(millennium_config_batch_test PRIVATE nlohmann_json::nlohmann_json Threads::Threads)
if(WIN32)
  target_compile_definitions(millennium_config_batch_test PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
endif()
add_test(NAME config_batch_compare_exchange COMMAND millennium_config_batch_test)
set_tests_properties(config_batch_compare_exchange PROPERTIES TIMEOUT 15)

add_executable(millennium_theme_state_test theme_state_test.cc
  ${CMAKE_SOURCE_DIR}/src/system/config.cc ${CMAKE_SOURCE_DIR}/src/bindings/theme_cfg.cc)
target_compile_features(millennium_theme_state_test PRIVATE cxx_std_23)
target_include_directories(millennium_theme_state_test BEFORE PRIVATE
  ${CMAKE_CURRENT_SOURCE_DIR}/stubs ${CMAKE_CURRENT_SOURCE_DIR}/../stubs ${CMAKE_SOURCE_DIR}/src/include)
target_link_libraries(millennium_theme_state_test PRIVATE nlohmann_json::nlohmann_json Threads::Threads)
if(WIN32)
  target_compile_definitions(millennium_theme_state_test PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
endif()
add_test(NAME theme_state_concurrent_rebuild COMMAND millennium_theme_state_test)
set_tests_properties(theme_state_concurrent_rebuild PROPERTIES TIMEOUT 15)

add_executable(millennium_theme_colors_benchmark EXCLUDE_FROM_ALL
  ${CMAKE_SOURCE_DIR}/scripts/benchmarks/theme-colors.cc
  ${CMAKE_SOURCE_DIR}/src/system/config.cc
  ${CMAKE_SOURCE_DIR}/src/bindings/default_cfg.cc
  ${CMAKE_SOURCE_DIR}/src/bindings/css_parser.cc)
target_compile_features(millennium_theme_colors_benchmark PRIVATE cxx_std_23)
target_include_directories(millennium_theme_colors_benchmark BEFORE PRIVATE
  ${CMAKE_CURRENT_SOURCE_DIR}/stubs
  ${CMAKE_CURRENT_SOURCE_DIR}/../stubs
  ${CMAKE_SOURCE_DIR}/src/include)
target_link_libraries(millennium_theme_colors_benchmark PRIVATE
  nlohmann_json::nlohmann_json Threads::Threads m_native)
if(WIN32)
  target_compile_definitions(millennium_theme_colors_benchmark PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
  target_link_libraries(millennium_theme_colors_benchmark PRIVATE bcrypt)
endif()
