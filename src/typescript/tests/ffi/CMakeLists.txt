find_program(BUN_EXECUTABLE bun
  HINTS ENV BUN_INSTALL
  PATH_SUFFIXES bin
)
if(NOT BUN_EXECUTABLE)
  message(FATAL_ERROR "bun was not found on PATH.")
endif()

# Normal CMake builds install and test only their private TypeScript workspace.
if(MILLENNIUM_TS_ROOT)
  set(_ffi_workspace_root "${MILLENNIUM_TS_ROOT}")
else()
  set(_ffi_workspace_root "${CMAKE_SOURCE_DIR}/src/typescript")
endif()

add_test(NAME ffi_install
  COMMAND "${BUN_EXECUTABLE}" install --frozen-lockfile
  WORKING_DIRECTORY "${_ffi_workspace_root}"
)
set_tests_properties(ffi_install PROPERTIES FIXTURES_SETUP ffi_deps)

add_test(NAME ffi_contract
  COMMAND "${BUN_EXECUTABLE}" test --preload "${_ffi_workspace_root}/tests/harness/setup.ts" "${_ffi_workspace_root}/tests/ffi"
  WORKING_DIRECTORY "${_ffi_workspace_root}"
)
set_tests_properties(ffi_contract PROPERTIES
  FIXTURES_REQUIRED ffi_deps
  ENVIRONMENT "MILLENNIUM_SOURCE_DIR=${CMAKE_SOURCE_DIR}"
)
