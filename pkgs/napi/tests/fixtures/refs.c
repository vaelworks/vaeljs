#include "napi.h"
#include <assert.h>
#include <stdlib.h>

/* Extra declarations not in minimal napi.h */
#ifndef _WIN32
int napi_create_reference(napi_env env, napi_value value, uint32_t initial_refcount, napi_ref *result);
int napi_delete_reference(napi_env env, napi_ref ref);
int napi_get_reference_value(napi_env env, napi_ref ref, napi_value *result);
int napi_reference_ref(napi_env env, napi_ref ref, uint32_t *result);
int napi_reference_unref(napi_env env, napi_ref ref, uint32_t *result);
#endif

static napi_ref g_ref = NULL;
static napi_ref g_ref2 = NULL;
static int g_null_buf_finalized = 0;

static napi_value make_ref(napi_env env, napi_callback_info info) {
    napi_value args[2];
    size_t argc = 2;
    int32_t initial = 0;
    assert(napi_get_cb_info(env, info, &argc, args, NULL, NULL) == 0);
    assert(napi_get_value_int32(env, args[1], &initial) == 0);
    if (g_ref) {
        assert(napi_delete_reference(env, g_ref) == 0);
        g_ref = NULL;
    }
    assert(napi_create_reference(env, args[0], (uint32_t)initial, &g_ref) == 0);
    napi_value out;
    assert(napi_create_int32(env, 1, &out) == 0);
    return out;
}

static napi_value get_ref(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value val = NULL;
    assert(g_ref != NULL);
    assert(napi_get_reference_value(env, g_ref, &val) == 0);
    if (!val) {
        napi_value undef;
        assert(napi_get_undefined(env, &undef) == 0);
        return undef;
    }
    return val;
}

static napi_value inc_ref(napi_env env, napi_callback_info info) {
    (void)info;
    uint32_t cnt = 0;
    int st = napi_reference_ref(env, g_ref, &cnt);
    napi_value out;
    assert(napi_create_int32(env, st == 0 ? (int32_t)cnt : -st, &out) == 0);
    return out;
}

static napi_value dec_ref(napi_env env, napi_callback_info info) {
    (void)info;
    uint32_t cnt = 0;
    int st = napi_reference_unref(env, g_ref, &cnt);
    napi_value out;
    assert(napi_create_int32(env, st == 0 ? (int32_t)cnt : -st, &out) == 0);
    return out;
}

static napi_value del_ref(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ref) {
        assert(napi_delete_reference(env, g_ref) == 0);
        g_ref = NULL;
    }
    napi_value out;
    assert(napi_create_int32(env, 1, &out) == 0);
    return out;
}

static napi_value make_ref2(napi_env env, napi_callback_info info) {
    napi_value args[2];
    size_t argc = 2;
    int32_t initial = 0;
    assert(napi_get_cb_info(env, info, &argc, args, NULL, NULL) == 0);
    assert(napi_get_value_int32(env, args[1], &initial) == 0);
    if (g_ref2) {
        assert(napi_delete_reference(env, g_ref2) == 0);
        g_ref2 = NULL;
    }
    assert(napi_create_reference(env, args[0], (uint32_t)initial, &g_ref2) == 0);
    napi_value out;
    assert(napi_create_int32(env, 1, &out) == 0);
    return out;
}

static napi_value get_ref2(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value val = NULL;
    assert(g_ref2 != NULL);
    assert(napi_get_reference_value(env, g_ref2, &val) == 0);
    if (!val) {
        napi_value undef;
        assert(napi_get_undefined(env, &undef) == 0);
        return undef;
    }
    return val;
}

static napi_value del_ref2(napi_env env, napi_callback_info info) {
    (void)info;
    if (g_ref2) {
        assert(napi_delete_reference(env, g_ref2) == 0);
        g_ref2 = NULL;
    }
    napi_value out;
    assert(napi_create_int32(env, 1, &out) == 0);
    return out;
}

static void null_buf_fin(napi_env env, void *data, void *hint) {
    assert(env != NULL);
    assert(data == NULL);
    assert(hint == (void *)&g_null_buf_finalized);
    g_null_buf_finalized++;
}

static napi_value make_null_ext_buf(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value buf;
    assert(napi_create_external_buffer(env, 0, NULL, null_buf_fin, &g_null_buf_finalized, &buf) == 0);
    return buf;
}

static napi_value null_buf_count(napi_env env, napi_callback_info info) {
    (void)info;
    napi_value out;
    assert(napi_create_int32(env, g_null_buf_finalized, &out) == 0);
    return out;
}

VAEL_NAPI_EXPORT napi_value napi_register_module_v1(napi_env env, napi_value exports) {
    const napi_property_descriptor methods[] = {
        { "makeRef", NULL, make_ref, NULL, NULL, NULL, 0, NULL },
        { "getRef", NULL, get_ref, NULL, NULL, NULL, 0, NULL },
        { "incRef", NULL, inc_ref, NULL, NULL, NULL, 0, NULL },
        { "decRef", NULL, dec_ref, NULL, NULL, NULL, 0, NULL },
        { "delRef", NULL, del_ref, NULL, NULL, NULL, 0, NULL },
        { "makeRef2", NULL, make_ref2, NULL, NULL, NULL, 0, NULL },
        { "getRef2", NULL, get_ref2, NULL, NULL, NULL, 0, NULL },
        { "delRef2", NULL, del_ref2, NULL, NULL, NULL, 0, NULL },
        { "makeNullExtBuf", NULL, make_null_ext_buf, NULL, NULL, NULL, 0, NULL },
        { "nullBufCount", NULL, null_buf_count, NULL, NULL, NULL, 0, NULL },
    };
    assert(napi_define_properties(env, exports, sizeof(methods)/sizeof(*methods), methods) == 0);
    return exports;
}
