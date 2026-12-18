//! Nginx and Apache web-server adapters with config validation before reload
//! and automatic last-known-good rollback on validation failure.

mod apache;
mod error;
mod nginx;
mod shared;

pub use apache::{
    delete_apache_vhost, disable_apache_vhost, discover_apache_runtime, discover_apache_vhosts,
    enable_apache_vhost, parse_apache_modules, parse_apache_version, render_apache_vhost_conf,
    upsert_apache_vhost, validate_apache_vhost_config, ApacheRuntimeStatus, ApacheVhostConfig,
    DiscoveredApacheVhost,
};
pub use error::WebServerError;
pub use nginx::{
    collect_stub_status, delete_server_block, disable_server_block, discover_active_includes,
    discover_server_blocks, discover_server_blocks_with_includes, enable_server_block,
    parse_stub_status, render_server_block_conf, upsert_server_block, validate_server_block_config,
    DiscoveredServerBlock, NginxServerBlockConfig, NginxStubStatus,
};
pub use shared::{
    apply_config_safely, detect_ownership, install_webserver, manage_service, test_config,
    verify_php_fpm_listener, PhpFpmListenerStatus, ServerBlockOwnership,
};

#[cfg(test)]
mod tests {
    use super::{
        delete_apache_vhost, delete_server_block, detect_ownership, discover_server_blocks,
        render_server_block_conf, upsert_apache_vhost, upsert_server_block, ApacheVhostConfig,
        NginxServerBlockConfig, ServerBlockOwnership, WebServerError,
    };
    use red_union_operation_executor::{CommandOutput, CommandRunner, CommandSpec, ExecutorError};
    use std::future::Future;
    use std::pin::Pin;

    struct OkRunner;
    impl CommandRunner for OkRunner {
        fn run<'a>(
            &'a self,
            _spec: &'a CommandSpec,
        ) -> Pin<Box<dyn Future<Output = Result<CommandOutput, ExecutorError>> + Send + 'a>>
        {
            Box::pin(async {
                Ok(CommandOutput {
                    exit_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                })
            })
        }
    }

    #[tokio::test]
    async fn server_block_ownership_discovery_and_crud_work() {
        let base = std::env::temp_dir().join(format!("ru-nginx-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        let ext_path = avail.join("external.conf");
        std::fs::write(
            &ext_path,
            "server {\n    listen 80;\n    server_name ext.local;\n}\n",
        )
        .expect("write external");
        assert_eq!(
            detect_ownership(&std::fs::read_to_string(&ext_path).expect("read")),
            ServerBlockOwnership::External
        );

        let ext_cfg = NginxServerBlockConfig {
            name: "external".into(),
            server_name: "ext.local".into(),
            listen_port: 80,
            root_dir: "/var/www/ext".into(),
            php_fpm_socket: None,
            ssl_cert_path: None,
            ssl_key_path: None,
        };
        assert!(matches!(
            upsert_server_block(&OkRunner, &avail, &ext_cfg).await,
            Err(WebServerError::ConfigValidationFailed(_))
        ));
        assert!(matches!(
            delete_server_block(&OkRunner, &avail, &enabled, "external").await,
            Err(WebServerError::ConfigValidationFailed(_))
        ));

        let managed_cfg = NginxServerBlockConfig {
            name: "app".into(),
            server_name: "app.example.com".into(),
            listen_port: 80,
            root_dir: "/var/www/app".into(),
            php_fpm_socket: Some("/run/php/php8.3-fpm.sock".into()),
            ssl_cert_path: None,
            ssl_key_path: None,
        };
        let conf = render_server_block_conf(&managed_cfg).expect("render");
        assert!(conf.contains("fastcgi_pass unix:/run/php/php8.3-fpm.sock;"));

        upsert_server_block(&OkRunner, &avail, &managed_cfg)
            .await
            .expect("upsert managed");

        let blocks = discover_server_blocks(&avail, &enabled).expect("discover");
        assert_eq!(blocks.len(), 2);
        let app_block = blocks
            .iter()
            .find(|b| b.name == "app.conf")
            .expect("app.conf");
        assert_eq!(app_block.ownership, ServerBlockOwnership::ManagedByRedUnion);
        assert_eq!(app_block.server_name.as_deref(), Some("app.example.com"));
        assert_eq!(
            app_block.php_fpm_socket.as_deref(),
            Some("/run/php/php8.3-fpm.sock")
        );

        delete_server_block(&OkRunner, &avail, &enabled, "app")
            .await
            .expect("delete managed");
        assert!(!avail.join("app.conf").exists());
    }

    #[tokio::test]
    async fn enable_disable_and_stub_status_work() {
        use super::{disable_server_block, enable_server_block, parse_stub_status};

        let base = std::env::temp_dir().join(format!("ru-nginx-en-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        let cfg = NginxServerBlockConfig {
            name: "site1".into(),
            server_name: "site1.local".into(),
            listen_port: 80,
            root_dir: "/var/www/site1".into(),
            php_fpm_socket: None,
            ssl_cert_path: None,
            ssl_key_path: None,
        };
        upsert_server_block(&OkRunner, &avail, &cfg)
            .await
            .expect("upsert");

        enable_server_block(&OkRunner, &avail, &enabled, "site1")
            .await
            .expect("enable");
        assert!(enabled.join("site1.conf").exists());

        disable_server_block(&OkRunner, &avail, &enabled, "site1")
            .await
            .expect("disable");
        assert!(!enabled.join("site1.conf").exists());
        assert!(avail.join("site1.conf").exists());

        let stub = "Active connections: 42 \nserver accepts handled requests\n 100 100 250 \nReading: 1 Writing: 2 Waiting: 39 \n";
        let parsed = parse_stub_status(stub).expect("parse stub_status");
        assert_eq!(parsed.active_connections, 42);
        assert_eq!(parsed.requests, 250);
        assert_eq!(parsed.waiting, 39);
        assert!(parse_stub_status("invalid").is_err());
    }

    #[tokio::test]
    async fn discover_server_blocks_with_includes_distinguishes_active_vs_inactive() {
        use super::discover_server_blocks_with_includes;

        let base = std::env::temp_dir().join(format!("ru-nginx-inc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        let app_conf = avail.join("app.conf");
        std::fs::write(
            &app_conf,
            "# Managed by Red Union\nserver {\n    listen 80;\n    server_name app.local;\n}\n",
        )
        .expect("write app.conf");
        std::fs::copy(&app_conf, enabled.join("app.conf")).expect("copy to enabled");

        let main_conf = base.join("nginx.conf");
        std::fs::write(&main_conf, "events {}\n").expect("write nginx.conf");
        let blocks = discover_server_blocks_with_includes(&main_conf, &base, &avail, &enabled)
            .expect("discover");
        assert!(!blocks[0].enabled, "must be inactive when not included");

        std::fs::write(&main_conf, "events {}\ninclude sites-enabled/app.conf;\n")
            .expect("write nginx.conf with include");
        let blocks2 = discover_server_blocks_with_includes(&main_conf, &base, &avail, &enabled)
            .expect("discover");
        assert!(blocks2[0].enabled, "must be active when included");
    }

    #[tokio::test]
    async fn collect_stub_status_reads_loopback_http_and_rejects_public_addr() {
        use super::collect_stub_status;
        use tokio::io::AsyncWriteExt;

        assert!(collect_stub_status("10.0.0.5:80", "/stub_status")
            .await
            .is_err());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr").to_string();
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req_buf = [0u8; 256];
                let _ = sock.read(&mut req_buf).await;
                let resp = "HTTP/1.1 200 OK\r\nContent-Length: 92\r\n\r\nActive connections: 7 \nserver accepts handled requests\n 20 20 55 \nReading: 1 Writing: 2 Waiting: 4 \n";
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });

        let status = collect_stub_status(&addr, "/stub_status")
            .await
            .expect("collect");
        assert_eq!(status.active_connections, 7);
        assert_eq!(status.requests, 55);
    }

    #[test]
    fn verify_php_fpm_listener_rejects_traversal_and_checks_existence() {
        use super::verify_php_fpm_listener;

        assert!(verify_php_fpm_listener("/run/php/../etc/passwd.sock").is_err());
        assert!(verify_php_fpm_listener("/tmp/evil.sock").is_err());
        let ok =
            verify_php_fpm_listener("/run/php/php0.0-nonexistent-test.sock").expect("valid path");
        assert!(ok.path_valid);
        assert!(!ok.socket_exists);
    }

    #[tokio::test]
    async fn apache_vhost_ownership_crud_and_php_handler_work() {
        use super::render_apache_vhost_conf;

        let base = std::env::temp_dir().join(format!("ru-apache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let avail = base.join("sites-available");
        let enabled = base.join("sites-enabled");
        std::fs::create_dir_all(&avail).expect("avail");
        std::fs::create_dir_all(&enabled).expect("enabled");

        std::fs::write(
            avail.join("ext.conf"),
            "<VirtualHost *:80>\nServerName ext.local\n</VirtualHost>\n",
        )
        .expect("write ext");
        let ext_cfg = ApacheVhostConfig {
            name: "ext".into(),
            server_name: "ext.local".into(),
            listen_port: 80,
            document_root: "/var/www/ext".into(),
            php_fpm_socket: None,
        };
        assert!(upsert_apache_vhost(&OkRunner, &avail, &ext_cfg)
            .await
            .is_err());
        assert!(delete_apache_vhost(&OkRunner, &avail, &enabled, "ext")
            .await
            .is_err());

        let managed = ApacheVhostConfig {
            name: "site_a".into(),
            server_name: "site-a.example.com".into(),
            listen_port: 80,
            document_root: "/var/www/site_a".into(),
            php_fpm_socket: Some("/run/php/php8.3-fpm.sock".into()),
        };
        let conf = render_apache_vhost_conf(&managed).expect("render");
        assert!(conf.contains("proxy:unix:/run/php/php8.3-fpm.sock|fcgi://localhost/"));

        upsert_apache_vhost(&OkRunner, &avail, &managed)
            .await
            .expect("upsert");
        assert!(avail.join("site_a.conf").exists());

        super::enable_apache_vhost(&OkRunner, &avail, &enabled, "site_a")
            .await
            .expect("enable");
        assert!(enabled.join("site_a.conf").exists());

        let discovered = super::discover_apache_vhosts(&avail, &enabled).expect("discover");
        assert_eq!(discovered.len(), 2);
        let site_a = discovered
            .iter()
            .find(|v| v.name == "site_a.conf")
            .expect("site_a");
        assert!(site_a.enabled);
        assert_eq!(site_a.ownership, ServerBlockOwnership::ManagedByRedUnion);
        assert_eq!(
            site_a.php_fpm_socket.as_deref(),
            Some("/run/php/php8.3-fpm.sock")
        );

        super::disable_apache_vhost(&OkRunner, &avail, &enabled, "site_a")
            .await
            .expect("disable");
        assert!(!enabled.join("site_a.conf").exists());

        delete_apache_vhost(&OkRunner, &avail, &enabled, "site_a")
            .await
            .expect("delete");
        assert!(!avail.join("site_a.conf").exists());
    }

    #[tokio::test]
    async fn apache_runtime_discovery_parses_version_modules_and_missing_binary() {
        use super::{discover_apache_runtime, parse_apache_modules, parse_apache_version};

        assert_eq!(
            parse_apache_version(
                "Server version: Apache/2.4.58 (Ubuntu)\nServer built: 2024-01-01\n"
            )
            .as_deref(),
            Some("Apache/2.4.58 (Ubuntu)")
        );
        let mods = parse_apache_modules(
            "Loaded Modules:\n core_module (static)\n proxy_fcgi_module (shared)\n",
        );
        assert_eq!(mods, vec!["core_module", "proxy_fcgi_module"]);

        let status = discover_apache_runtime(&OkRunner).await.expect("discover");
        assert!(status.installed);
        assert_eq!(status.service_unit, "apache2.service");
        assert_eq!(status.service_state, "active");
        assert_eq!(status.main_config_path, "/etc/apache2/apache2.conf");
    }
}
