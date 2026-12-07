// StemPilot streaming adapter for demucs.cpp (MIT). No audio IO or network here.
#include "model.hpp"
#include "dsp.hpp"
#include <cmath>
#include <memory>
#include <stdexcept>

namespace {
constexpr int samples = 343980; // HTDemucs training segment: 7.8 s at 44.1 kHz.
struct Engine {
    std::shared_ptr<const demucscpp::demucs_model> model;
    explicit Engine(std::shared_ptr<const demucscpp::demucs_model> weights) : model(std::move(weights)) {}
    demucscpp::demucs_segment_buffers buffers{2, samples, 4};
    demucscpp::stft_buffers stft{buffers.padded_segment_samples};
};
struct Cancelled {};
}

extern "C" void *SP_OPEN(const char *path) noexcept {
    try {
        auto model = std::make_shared<demucscpp::demucs_model>();
        if (!demucscpp::load_demucs_model(std::string(path), model.get()) || !model->is_4sources) return nullptr;
        return new Engine(std::move(model));
    } catch (...) { return nullptr; }
}

extern "C" void *SP_CLONE(void *ptr) noexcept {
    if (!ptr) return nullptr;
    try { return new Engine(static_cast<Engine *>(ptr)->model); } catch (...) { return nullptr; }
}

extern "C" void SP_CLOSE(void *ptr) noexcept {
    delete static_cast<Engine *>(ptr);
}

extern "C" int SP_SEGMENT(
    void *ptr, const float *input, int frames, float *output,
    int (*progress)(float, void *), void *context) noexcept {
    if (!ptr || !input || !output || !progress || frames < 1 || frames > samples) return 3;
    try {
        auto &e = *static_cast<Engine *>(ptr);
        const int left = (samples - frames) / 2;
        e.buffers.mix.setZero();
        for (int i = 0; i < frames; ++i) {
            for (int c = 0; c < 2; ++c) {
                const float value = input[2 * i + c];
                if (!std::isfinite(value)) return 3;
                e.buffers.mix(c, i + left) = value;
            }
        }
        auto cb = [&](float value, const std::string &) {
            if (progress(value, context)) throw Cancelled{};
        };
        // Explicit zero shifts. Identical inputs use the same inference path.
        demucscpp::model_inference(*e.model, e.buffers, e.stft, cb, 0.f, 1.f);
        for (int s = 0; s < 4; ++s)
            for (int i = 0; i < frames; ++i)
                for (int c = 0; c < 2; ++c) {
                    const float value = e.buffers.targets_out(s, c, i + left);
                    if (!std::isfinite(value)) return 3;
                    output[s * frames * 2 + i * 2 + c] = value;
                }
        return 0;
    } catch (const Cancelled &) { return 1; }
      catch (const std::bad_alloc &) { return 2; }
      catch (...) { return 3; }
}
