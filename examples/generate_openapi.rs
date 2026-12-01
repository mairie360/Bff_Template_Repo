//! `cargo open_api`: prints the OpenAPI document the BFF serves (CI `build` job, publish-openapi-rust).

fn main() {
    print!("{}", bff_template::openapi::CONTRACT);
}
