// SPDX-License-Identifier: GPL-3.0-only
// OCR-15. C ABI boundary for the existing CTranslate2 4.9.4 MSVC runtime.
#include <ctranslate2/translator.h>
using namespace ctranslate2;
extern "C" __declspec(dllexport) Translator* create_translator(const char* path) noexcept {
  try {
    ReplicaPoolConfig config;
    config.num_threads_per_replica = 4;
    return new Translator(path,Device::CPU,ComputeType::DEFAULT,{0},false,config);
  } catch (...) { return nullptr; }
}
extern "C" __declspec(dllexport) void free_translator(Translator* ptr) noexcept {delete ptr;}
extern "C" __declspec(dllexport) bool translate_tokens(Translator* ptr, const char* const* words, size_t count,
                                                     char* dst, size_t capacity) noexcept {
  try {
    TranslationOptions opts;
    opts.beam_size = 3;
    opts.max_decoding_length = 512;
    std::vector<std::string> tokens(words, words+count);
    auto result=ptr->translate_batch({tokens},opts);
    std::string buffer;
    for(const auto& word: result.at(0).output()) buffer+=word;
    if(buffer.size()>=capacity) return false;
    memcpy(dst,buffer.c_str(),buffer.size()+1);
    return true;
  } catch (...) {return false;}
}
