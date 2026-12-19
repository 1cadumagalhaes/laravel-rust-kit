//! A source-owned provider, edited by the developer, proving that application providers coexist
//! with the reusable kit modules.
//!
//! It adds no migration and no navigation entry: the shell is built by the kit, and the product
//! decorates it. Its page reads the shared `navigation` prop, which shows that navigation
//! filtering is not module-specific.

use kit_core::{InertiaPage, PageContractDef, PageContractRegistryExt, render_page};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::Request;
use serde::Serialize;

/// The component this provider renders.
pub const COMPONENT: &str = "Product/Info";

/// The source-owned product page's props.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductInfoProps {
    /// The product's name.
    pub product_name: String,
    /// The kit contract version this application implements.
    pub kit_version: String,
}

impl InertiaPage for ProductInfoProps {
    const COMPONENT: &'static str = "Product/Info";
}

/// Adds the `/product-info` page to the shell.
pub struct AppProductServiceProvider;

impl ServiceProvider for AppProductServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.page_contracts().register(PageContractDef::new(
            ProductInfoProps::COMPONENT,
            "ProductInfoProps",
            "app",
        ));

        app.routing().web(|route| {
            route.get("/product-info", product_info);
        });
    }
}

async fn product_info(_request: Request) -> laravel::Result<laravel::inertia::Page> {
    Ok(render_page(ProductInfoProps {
        product_name: "Module Spike".to_owned(),
        kit_version: "0.1.0".to_owned(),
    }))
}
