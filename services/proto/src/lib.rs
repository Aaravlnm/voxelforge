pub fn add(left: u64, right: u64) -> u64 {
    left + right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        let result = add(2, 2);
        assert_eq!(result, 4);
    }
}

pub mod user {
    tonic::include_proto!("user"); // The package name in user.proto
}

pub mod grid {
    tonic::include_proto!("grid"); // The package name in grid.proto
}

pub mod common {
    tonic::include_proto!("common"); // The package name in grid.proto
}
