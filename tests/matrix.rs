use sciimg::matrix::Matrix;

#[test]
fn matmul4_preserves_identity_on_both_sides() {
    let matrix = Matrix::new_from_array(&[
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0,
    ]);
    for product in [
        Matrix::identity().multiply(&matrix),
        matrix.multiply(&Matrix::identity()),
    ] {
        for row in 0..4 {
            for column in 0..4 {
                assert_eq!(product.get(column, row), matrix.get(column, row));
            }
        }
    }
}

#[test]
fn matmul4_computes_all_four_rows() {
    let a = Matrix::new_from_array(&[
        2.0, -1.0, 3.0, 4.0, 0.0, 1.0, 2.0, 5.0, 3.0, 1.0, 0.0, -2.0, 1.0, 2.0, 4.0, 1.0,
    ]);
    let b = Matrix::new_from_array(&[
        1.0, 0.0, 5.0, 2.0, 2.0, 1.0, 3.0, 0.0, 4.0, -2.0, 1.0, 3.0, 1.0, 2.0, -1.0, 4.0,
    ]);
    let product = Matrix::matmul4(&a, &b);
    for row in 0..4 {
        for column in 0..4 {
            // Match the column-major multiplication used by the matrix API.
            let expected: f64 = (0..4).map(|k| a.get(row, k) * b.get(k, column)).sum();
            assert_eq!(product.get(row, column), expected, "({row}, {column})");
        }
    }
}
