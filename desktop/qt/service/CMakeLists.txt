# SPDX-License-Identifier: GPL-3.0-or-later
# The only code that knows the protos. Their generated types stay in here: krtek-rpc is linked
# PRIVATE, so nothing that uses krtek-service sees its headers.
set(proto_dir "${KRTEK_REPOSITORY}/mullvad-management-interface/proto")
set(protos "${proto_dir}/management_interface.proto" "${proto_dir}/relay_selector.proto")

qt_add_library(krtek-rpc STATIC)
qt_add_protobuf(krtek-rpc PROTO_FILES ${protos} PROTO_INCLUDES "${proto_dir}")
qt_add_grpc(krtek-rpc CLIENT PROTO_FILES ${protos} PROTO_INCLUDES "${proto_dir}")
# rpc/ has the header for descriptor.proto that Qt does not come with.
target_include_directories(krtek-rpc SYSTEM PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/rpc")
target_link_libraries(krtek-rpc PUBLIC Qt6::Protobuf Qt6::ProtobufWellKnownTypes Qt6::Grpc)
# management_interface.qpb.cpp alone takes GCC up to 6 GB. Without debug information, with less
# optimization and with earlier garbage collection it takes 2.6 GB. Only one of these files is
# compiled at a time.
target_compile_options(krtek-rpc PRIVATE -O1 -g0
    "$<$<CXX_COMPILER_ID:GNU>:SHELL:--param ggc-min-expand=10 --param ggc-min-heapsize=32768>")
set_property(GLOBAL APPEND PROPERTY JOB_POOLS krtek_rpc=1)
set_target_properties(krtek-rpc PROPERTIES JOB_POOL_COMPILE krtek_rpc)

file(GLOB sources CONFIGURE_DEPENDS *.cpp *.h)
qt_add_library(krtek-service STATIC ${sources})
krtek_run_moc_for_new_files(krtek-service)
target_include_directories(krtek-service INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(krtek-service PUBLIC krtek-core PRIVATE krtek-rpc krtek-options)
