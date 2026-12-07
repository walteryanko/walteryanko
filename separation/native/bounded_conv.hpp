// StemPilot: tile the exact upstream transposed-convolution GEMM to avoid
// materializing a >1 GiB im2col matrix on Android. Same kernels, layout and bias.
template <int Cin, int Cout, int Kh, int Kw, int Sh, int Sw, int Ph, int Pw, int Dh, int Dw, bool Gelu>
Eigen::Tensor3dXf bounded_transposed(const Eigen::Tensor3dXf &x,
    const Eigen::Tensor4dXf &weights, const Eigen::Tensor1dXf &bias) {
    const int eh = (x.dimension(1) - 1) * Sh + Kh + (Kh - 1) * (Dh - 1);
    const int ew = (x.dimension(2) - 1) * Sw + Kw + (Kw - 1) * (Dw - 1);
    const int oh = eh - 2 * Ph, ow = ew - 2 * Pw;
    Eigen::MatrixXf kernel(Cout, Cin * Kh * Kw);
    for (int c = 0; c < Cin; ++c) for (int kh = 0; kh < Kh; ++kh)
        for (int kw = 0; kw < Kw; ++kw) for (int o = 0; o < Cout; ++o)
            kernel(o, c * Kh * Kw + kh * Kw + kw) = weights(c, o, kh, kw);
    Eigen::Tensor3dXf result(Cout, oh, ow);
    for (int start = 0; start < oh * ow; start += 1024) {
        const int count = std::min(1024, oh * ow - start);
        Eigen::MatrixXf columns(count, Cin * Kh * Kw);
        columns.setZero();
        for (int c = 0; c < Cin; ++c) for (int kh = 0; kh < Kh; ++kh)
            for (int kw = 0; kw < Kw; ++kw) for (int i = 0; i < count; ++i) {
                const int h = (start + i) / ew + Ph - kh * Dh;
                const int w = (start + i) % ew + Pw - kw * Dw;
                if (h >= 0 && w >= 0 && h % Sh == 0 && w % Sw == 0 &&
                    h / Sh < x.dimension(1) && w / Sw < x.dimension(2))
                    columns(i, c * Kh * Kw + kh * Kw + kw) = x(c, h / Sh, w / Sw);
            }
        Eigen::MatrixXf block = columns * kernel.transpose();
        for (int o = 0; o < Cout; ++o) for (int i = 0; i < count; ++i) {
            const float v = block(i, o) + bias(o);
            result(o, (start + i) / ow, (start + i) % ow) = Gelu ?
                0.5f * v * (1.0f + std::erf(v / std::sqrt(2.0f))) : v;
        }
    }
    return result;
}
