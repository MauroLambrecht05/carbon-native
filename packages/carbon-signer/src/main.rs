use carbon_signer::{generate, sign_file, verify_file, rotate, Purpose};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        print_usage();
        return Ok(());
    }

    match args[1].as_str() {
        "generate" => cmd_generate(&args[2..])?,
        "sign" => cmd_sign(&args[2..])?,
        "verify" => cmd_verify(&args[2..])?,
        "rotate" => cmd_rotate(&args[2..])?,
        _ => {
            eprintln!("Unknown command: {}", args[1]);
            print_usage();
        }
    }

    Ok(())
}

fn cmd_generate(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut name = String::new();
    let mut out_dir = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    out_dir.push(".carbon/keys");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" if i + 1 < args.len() => {
                name = args[i + 1].clone();
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => i += 1,
        }
    }

    if name.is_empty() {
        eprintln!("Error: --name is required");
        return Ok(());
    }

    std::fs::create_dir_all(&out_dir)?;

    rpassword::prompt_password("Enter password: ")?;
    let password = rpassword::prompt_password("Enter password: ")?;
    let password_confirm = rpassword::prompt_password("Confirm password: ")?;

    if password != password_confirm {
        eprintln!("Error: passwords do not match");
        return Ok(());
    }

    let (_vk, pubkey_path, seckey_path) = generate(&name, &password, &out_dir)?;

    println!("Generated keypair:");
    println!("  Public key: {}", pubkey_path.display());
    println!("  Secret key: {}", seckey_path.display());

    Ok(())
}

fn cmd_sign(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.is_empty() {
        eprintln!("Error: file path required");
        return Ok(());
    }

    let file = PathBuf::from(&args[0]);
    let mut key_file = PathBuf::from(&format!("{}.key", file.display()));
    let mut purpose = Purpose::App;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--key" if i + 1 < args.len() => {
                key_file = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--purpose" if i + 1 < args.len() => {
                purpose = match args[i + 1].as_str() {
                    "plugin" => Purpose::Plugin,
                    _ => Purpose::App,
                };
                i += 2;
            }
            _ => i += 1,
        }
    }

    let password = rpassword::prompt_password("Enter password: ")?;
    let sig_path = sign_file(&file, &key_file, &password, purpose)?;

    println!("Signed: {}", sig_path.display());

    Ok(())
}

fn cmd_verify(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.is_empty() {
        eprintln!("Error: file path required");
        return Ok(());
    }

    let file = PathBuf::from(&args[0]);
    let mut sig_file = PathBuf::from(&format!("{}.sig", file.display()));
    let mut pubkey_file = PathBuf::from("pubkey.pub");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--sig" if i + 1 < args.len() => {
                sig_file = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--pubkey" if i + 1 < args.len() => {
                pubkey_file = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => i += 1,
        }
    }

    verify_file(&file, &sig_file, &pubkey_file)?;
    println!("Signature verified successfully");

    Ok(())
}

fn cmd_rotate(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut key_file = PathBuf::from(".carbon/keys/default.key");
    let mut out_dir = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    out_dir.push(".carbon/keys");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--key" if i + 1 < args.len() => {
                key_file = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => i += 1,
        }
    }

    let old_password = rpassword::prompt_password("Enter current password: ")?;
    let new_password = rpassword::prompt_password("Enter new password: ")?;
    let new_password_confirm = rpassword::prompt_password("Confirm new password: ")?;

    if new_password != new_password_confirm {
        eprintln!("Error: new passwords do not match");
        return Ok(());
    }

    std::fs::create_dir_all(&out_dir)?;

    let _entry = rotate(&key_file, &old_password, &out_dir, &new_password)?;

    println!("Key rotation completed successfully");

    Ok(())
}

fn print_usage() {
    eprintln!(
        r#"carbon-signer — Ed25519 signing and key management

Usage:
  carbon-signer generate --name <name> [--out <dir>]
  carbon-signer sign <file> [--key <path>] [--purpose app|plugin]
  carbon-signer verify <file> [--sig <path>] [--pubkey <path>]
  carbon-signer rotate [--key <path>] [--out <dir>]
"#
    );
}
