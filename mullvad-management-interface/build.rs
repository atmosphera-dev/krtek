fn main() {
    // Compile both proto files together so they can reference each other
    tonic_prost_build::configure()
        .with_extended_rust_types(true)
        .skip_debug([
            ".mullvad_daemon.management_interface.HomeImportRequest",
            ".mullvad_daemon.management_interface.HomeImportRequest.source",
            ".mullvad_daemon.management_interface.HomeImportConfiguration",
            ".mullvad_daemon.management_interface.HomeImportManual",
            ".mullvad_daemon.management_interface.HomeImportDraft",
            ".mullvad_daemon.management_interface.HomeImportRoutes",
            ".mullvad_daemon.management_interface.WeatherRequest",
            ".mullvad_daemon.management_interface.WeatherResponse",
            ".mullvad_daemon.management_interface.PingRouteRequest",
            ".mullvad_daemon.management_interface.ToolRouteInfo",
            ".mullvad_daemon.management_interface.DnsCheckRequest",
            ".mullvad_daemon.management_interface.DnsCheckAnswer",
            ".mullvad_daemon.management_interface.DnsCheckResponse",
        ])
        .compile_protos(
            &[
                "proto/management_interface.proto",
                "proto/relay_selector.proto",
            ],
            &["proto/"],
        )
        .unwrap();
}
