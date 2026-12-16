use atoman::{Config, ConfigExt};
use serde::{Deserialize, Serialize};

/// Application options.
#[derive(Debug, Clone, Serialize, Deserialize, Config)]
pub struct Options {
    /// User name.
    pub name: String,
    /// User age.
    pub age: u32,
}

impl ::std::default::Default for Options {
    fn default() -> Self {
        Self {
            name: "Bob".to_owned(),
            age: 23,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // initialize the global config using the generated init() method.
    Options::init(".app/options.toml").await?;

    // printing the data
    println!("{:?}", Options::get());

    // access to fields via the Arc<Options> (lock-free)
    assert_eq!(Options::get().name, "Bob");
    assert_eq!(Options::get().age, 23);

    // modify the data using the asynchronous StateGuard lock.
    {
        let mut cfg = Options::lock().await;
        cfg.age = 24;
        cfg.save().await?; // write it atomically to the disk (ConfigExt).
    }

    // checking the updated value
    assert_eq!(Options::get().age, 24);

    // get the current path to the configuration file.
    println!("Config path: {:?}", Options::path());

    tokio::fs::remove_file("options.toml").await?;
    Ok(())
}
