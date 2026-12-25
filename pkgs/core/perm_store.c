#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#include <windows.h>
static INIT_ONCE g_lock_once = INIT_ONCE_STATIC_INIT;
static CRITICAL_SECTION g_lock;

static BOOL CALLBACK init_lock_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    InitializeCriticalSection(&g_lock);
    return TRUE;
}

static void lock_store(void) {
    InitOnceExecuteOnce(&g_lock_once, init_lock_cb, NULL, NULL);
    EnterCriticalSection(&g_lock);
}

static void unlock_store(void) {
    LeaveCriticalSection(&g_lock);
}
#else
#include <pthread.h>
static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;

static void lock_store(void) {
    pthread_mutex_lock(&g_lock);
}

static void unlock_store(void) {
    pthread_mutex_unlock(&g_lock);
}
#endif

typedef struct {
    uint64_t id;
    uint8_t *data;
    size_t len;
} PermSlot;

static PermSlot *g_slots = NULL;
static size_t g_cap = 0;
static uint64_t g_next_id = 1;

uint64_t vael_core_perm_store_insert(const uint8_t *json, size_t len) {
    uint8_t *copy = (uint8_t *)malloc(len > 0 ? len : 1);
    if (copy == NULL) {
        return 0;
    }
    if (len > 0 && json != NULL) {
        memcpy(copy, json, len);
    }

    lock_store();
    size_t idx = g_cap;
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == 0) {
            idx = i;
            break;
        }
    }
    if (idx == g_cap) {
        size_t new_cap = g_cap == 0 ? 16 : g_cap * 2;
        PermSlot *grown = (PermSlot *)realloc(g_slots, new_cap * sizeof(PermSlot));
        if (grown == NULL) {
            unlock_store();
            free(copy);
            return 0;
        }
        memset(grown + g_cap, 0, (new_cap - g_cap) * sizeof(PermSlot));
        g_slots = grown;
        g_cap = new_cap;
    }

    uint64_t id = g_next_id++;
    if (g_next_id == 0) {
        g_next_id = 1;
    }
    g_slots[idx].id = id;
    g_slots[idx].data = copy;
    g_slots[idx].len = len;
    unlock_store();
    return id;
}

int32_t vael_core_perm_store_get(uint64_t slot_id, uint8_t *out, size_t cap, size_t *out_len) {
    if (slot_id == 0) {
        if (out_len != NULL) {
            *out_len = 0;
        }
        return -1;
    }

    lock_store();
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            size_t len = g_slots[i].len;
            if (out_len != NULL) {
                *out_len = len;
            }
            if (cap < len) {
                unlock_store();
                return -2;
            }
            if (len > 0 && out != NULL) {
                memcpy(out, g_slots[i].data, len);
            }
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    if (out_len != NULL) {
        *out_len = 0;
    }
    return -1;
}

void vael_core_perm_store_remove(uint64_t slot_id) {
    if (slot_id == 0) {
        return;
    }
    uint8_t *to_free = NULL;
    lock_store();
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            to_free = g_slots[i].data;
            g_slots[i].id = 0;
            g_slots[i].data = NULL;
            g_slots[i].len = 0;
            break;
        }
    }
    unlock_store();
    free(to_free);
}
