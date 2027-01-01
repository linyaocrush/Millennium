find_program(BUN_EXECUTABLE bun REQUIRED)
include("${MILLENNIUM_BASE}/scripts/cmake/stage_build_inputs.cmake")
set(TS_SOURCE_ROOT "${MILLENNIUM_BASE}/src/typescript")
set(TS_ROOT    "${CMAKE_CURRENT_BINARY_DIR}/typescript")
set(MILLENNIUM_TS_ROOT "${TS_ROOT}")
# The top-level test directory must use this same configuration's workspace.
set(MILLENNIUM_TS_ROOT "${TS_ROOT}" PARENT_SCOPE)
set(TS_STAMPS  "${CMAKE_CURRENT_BINARY_DIR}/ts_stamps")
set(TS_BUILDER "${MILLENNIUM_BASE}/scripts/cmake/typescript_build.cmake")
millennium_stage_tree("${TS_SOURCE_ROOT}" "${TS_ROOT}" _ts_inputs)
# Preserve the frontend's relative imports of src/locales.
millennium_stage_tree("${MILLENNIUM_BASE}/src/locales" "${CMAKE_CURRENT_BINARY_DIR}/locales" _locale_inputs)
file(MAKE_DIRECTORY "${TS_STAMPS}")

add_custom_command(
    OUTPUT  "${TS_STAMPS}/install.stamp"
    COMMAND ${CMAKE_COMMAND}
        -D "BUN=${BUN_EXECUTABLE}"
        -D "PKG=install"
        -D "DIR=${TS_ROOT}"
        -D "RUN_INSTALL=1"
        -P "${TS_BUILDER}"
    COMMAND ${CMAKE_COMMAND} -E touch "${TS_STAMPS}/install.stamp"
    DEPENDS
        "${TS_ROOT}/package.json"
        "${TS_ROOT}/bun.lock"
        "${TS_ROOT}/ttc/package.json"
        "${TS_ROOT}/sdk/package.json"
        "${TS_ROOT}/frontend/package.json"
        "${TS_ROOT}/tests/harness/package.json"
        "${TS_ROOT}/tests/ffi/package.json"
        "${TS_BUILDER}"
    COMMENT "TypeScript: bun install"
    VERBATIM
)
add_custom_target(ts_install DEPENDS "${TS_STAMPS}/install.stamp")

set(_src_ttc ${_ts_inputs})
list(FILTER _src_ttc INCLUDE REGEX "/ttc/")
set(_src_sdk ${_ts_inputs})
list(FILTER _src_sdk INCLUDE REGEX "/sdk/")
set(_src_core ${_ts_inputs})
list(FILTER _src_core INCLUDE REGEX "/frontend/")
set(_ts_outputs_ttc "${TS_ROOT}/ttc/dist/index.js")
set(_ts_outputs_sdk
    "${TS_ROOT}/sdk/build/millennium.js"
    "${TS_ROOT}/sdk/build/millennium.js.map"
    "${TS_ROOT}/sdk/build/api/api.d.ts"
)
set(_ts_outputs_core "${TS_ROOT}/.frontend.bin")

macro(_ts_package _name _dir)
  set(_stamp "${TS_STAMPS}/${_name}.stamp")
  file(RELATIVE_PATH _reldir "${CMAKE_CURRENT_BINARY_DIR}" "${_dir}")
  add_custom_command(
        OUTPUT  "${_stamp}"
        BYPRODUCTS ${_ts_outputs_${_name}}
        COMMAND ${CMAKE_COMMAND}
            -D "BUN=${BUN_EXECUTABLE}"
            -D "PKG=${_name}"
            -D "DIR=${_dir}"
            -P "${TS_BUILDER}"
        COMMAND ${CMAKE_COMMAND} -E touch "${_stamp}"
        DEPENDS
            "${TS_STAMPS}/install.stamp"
            "${TS_BUILDER}"
            "${TS_ROOT}/.millennium-inputs.txt"
            ${ARGN}
        COMMENT "Building TS library ${_reldir}"
        VERBATIM
    )
  add_custom_target(ts_${_name} DEPENDS "${_stamp}")
  add_dependencies(ts_${_name} ts_install)
endmacro()

_ts_package(ttc "${TS_ROOT}/ttc"
    "${TS_ROOT}/ttc/package.json"
    "${TS_ROOT}/ttc/rollup.config.js"
    ${_src_ttc}
)

_ts_package(sdk "${TS_ROOT}/sdk"
    "${TS_STAMPS}/ttc.stamp"
    "${TS_ROOT}/sdk/package.json"
    "${TS_ROOT}/sdk/rollup.config.js"
    "${TS_ROOT}/sdk/tsconfig.json"
    ${_src_sdk}
)
add_dependencies(ts_sdk ts_ttc)

_ts_package(core "${TS_ROOT}/frontend"
    "${TS_STAMPS}/sdk.stamp"
    "${TS_ROOT}/frontend/package.json"
    ${_src_core}
    ${_locale_inputs}
    "${CMAKE_CURRENT_BINARY_DIR}/locales/.millennium-inputs.txt"
)
add_dependencies(ts_core ts_sdk)

set(_virtfs_h "${CMAKE_CURRENT_BINARY_DIR}/include/millennium/virtfs.h")
if(WIN32 AND (CMAKE_BUILD_TYPE STREQUAL "Release" OR CMAKE_BUILD_TYPE STREQUAL "RelWithDebInfo"))
  set(_virtfs_outputs "${_virtfs_h}" "${CMAKE_CURRENT_BINARY_DIR}/resources.rc")
else()
  set(_virtfs_outputs "${_virtfs_h}")
endif()
file(GLOB _class_map_files CONFIGURE_DEPENDS "${MILLENNIUM_BASE}/src/class_maps/*.json")
file(CONFIGURE OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/class_map_inputs.txt" CONTENT "${_class_map_files}\n" @ONLY)

add_custom_command(
    OUTPUT  ${_virtfs_outputs}
    COMMAND ${CMAKE_COMMAND}
        -D "MILLENNIUM_BASE=${MILLENNIUM_BASE}"
        -D "MILLENNIUM_GENERATED_DIR=${CMAKE_CURRENT_BINARY_DIR}"
        -D "MILLENNIUM_TS_ROOT=${TS_ROOT}"
        -D "CMAKE_BUILD_TYPE=${CMAKE_BUILD_TYPE}"
        -P "${MILLENNIUM_BASE}/scripts/cmake/generate_virtfs.cmake"
    DEPENDS
        "${TS_STAMPS}/sdk.stamp"
        "${TS_STAMPS}/core.stamp"
        ${_class_map_files}
        "${CMAKE_CURRENT_BINARY_DIR}/class_map_inputs.txt"
        "${MILLENNIUM_BASE}/scripts/cmake/generate_virtfs.cmake"
    COMMENT "Generating virtfs.h"
    VERBATIM
)
add_custom_target(virtfs_header DEPENDS "${_virtfs_h}")
add_dependencies(virtfs_header ts_sdk ts_core)
