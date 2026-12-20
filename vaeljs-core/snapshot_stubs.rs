// Generated stub extensions for the `vaeljs-core` startup snapshot (W2-5).
//
// Hand-maintained mirror of the canonical runtime extension list: each
// module defines inert `#[op2]` stubs with the same names the real
// extension registers, in the same order and count. `build.rs` parses
// the real `deno_core::extension!` invocations and refuses to build a
// snapshot when these counts drift, falling back to source evaluation.
// Do not edit op lists here without updating the table in `build.rs`.

mod stub_0 {
    #[deno_core::op2(fast)]
    pub fn op_vael_load_factory() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_telemetry_host_locked() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_telemetry_otel_allowed() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_telemetry_log_file_allowed() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_telemetry_has_host_sink() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_telemetry_host_sink() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_telemetry_emit_tracing() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_log_file_open() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_log_file_write() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_log_file_flush() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_log_file_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_console_is_proxy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_console_is_error() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_console_regexp_parts() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_console_own_keys() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_test_active_work_ids() {}
    deno_core::extension!(vaeljs_builtins_lazy, ops = [op_vael_load_factory, op_vael_telemetry_host_locked, op_vael_telemetry_otel_allowed, op_vael_telemetry_log_file_allowed, op_vael_telemetry_has_host_sink, op_vael_telemetry_host_sink, op_vael_telemetry_emit_tracing, op_vael_log_file_open, op_vael_log_file_write, op_vael_log_file_flush, op_vael_log_file_close, op_vael_console_is_proxy, op_vael_console_is_error, op_vael_console_regexp_parts, op_vael_console_own_keys, op_vael_test_active_work_ids]);
}

mod stub_1 {
    #[deno_core::op2(fast)]
    pub fn op_vael_age_generate_identity() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_age_identity_to_recipient() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_age_encrypt() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_age_decrypt() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_age_inspect() {}
    deno_core::extension!(vaeljs_age, ops = [op_vael_age_generate_identity, op_vael_age_identity_to_recipient, op_vael_age_encrypt, op_vael_age_decrypt, op_vael_age_inspect]);
}

mod stub_2 {
    #[deno_core::op2(fast)]
    pub fn op_vael_assert_observe_promise() {}
    deno_core::extension!(vaeljs_assert, ops = [op_vael_assert_observe_promise]);
}

mod stub_3 {
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_dispose() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_next() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_following() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_now() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_cron_active() {}
    deno_core::extension!(vaeljs_cron, ops = [op_vael_cron_create, op_vael_cron_dispose, op_vael_cron_next, op_vael_cron_following, op_vael_cron_wait, op_vael_cron_now, op_vael_cron_active]);
}

mod stub_4 {
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_generate_envelope_key() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_random_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_random_int() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_timing_safe_equal() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_encrypt() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_decrypt() {}
    deno_core::extension!(vaeljs_crypto, ops = [op_vael_crypto_generate_envelope_key, op_vael_crypto_random_bytes, op_vael_crypto_random_int, op_vael_crypto_timing_safe_equal, op_vael_crypto_encrypt, op_vael_crypto_decrypt]);
}

mod stub_5 {
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_blake3() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_blake3_keyed() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_blake3_derive_key() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_blake2b() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_blake2s() {}
    deno_core::extension!(vaeljs_crypto_blake, ops = [op_vael_crypto_blake3, op_vael_crypto_blake3_keyed, op_vael_crypto_blake3_derive_key, op_vael_crypto_blake2b, op_vael_crypto_blake2s]);
}

mod stub_6 {
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_update() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_final() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_set_aad() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_set_tag() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_get_tag() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_set_padding() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_cipher_release() {}
    deno_core::extension!(vaeljs_crypto_cipher, ops = [op_vael_crypto_cipher_create, op_vael_crypto_cipher_update, op_vael_crypto_cipher_final, op_vael_crypto_cipher_set_aad, op_vael_crypto_cipher_set_tag, op_vael_crypto_cipher_get_tag, op_vael_crypto_cipher_set_padding, op_vael_crypto_cipher_release]);
}

mod stub_7 {
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hash_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hmac_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hash_release() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hash_update() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hash_digest() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hmac_verify() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_async_join() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_pbkdf2() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_pbkdf2_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_password_async_join() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_bcrypt_hash() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_bcrypt_hash_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_bcrypt_verify() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_bcrypt_verify_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_scrypt() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_scrypt_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_hmac_verify_async_submit() {}
    deno_core::extension!(vaeljs_crypto_hash, ops = [op_vael_crypto_hash_create, op_vael_crypto_hmac_create, op_vael_crypto_hash_release, op_vael_crypto_hash_update, op_vael_crypto_hash_digest, op_vael_crypto_hmac_verify, op_vael_crypto_async_submit, op_vael_crypto_async_join, op_vael_crypto_pbkdf2, op_vael_crypto_pbkdf2_async_submit, op_vael_crypto_password_async_join, op_vael_crypto_bcrypt_hash, op_vael_crypto_bcrypt_hash_async_submit, op_vael_crypto_bcrypt_verify, op_vael_crypto_bcrypt_verify_async_submit, op_vael_crypto_scrypt, op_vael_crypto_scrypt_async_submit, op_vael_crypto_hmac_verify_async_submit]);
}

mod stub_8 {
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_shamir_split() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_shamir_split_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_shamir_combine() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_shamir_combine_async_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_shamir_async_join() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_crypto_shamir_take_result() {}
    deno_core::extension!(vaeljs_crypto_shamir, ops = [op_vael_crypto_shamir_split, op_vael_crypto_shamir_split_async_submit, op_vael_crypto_shamir_combine, op_vael_crypto_shamir_combine_async_submit, op_vael_crypto_shamir_async_join, op_vael_crypto_shamir_take_result]);
}

mod stub_9 {
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_is_proxy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_is_ordinary_object() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_encode() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_decode() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_submit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_join() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_register() {}
    deno_core::extension!(vaeljs_fs, ops = [op_vael_fs_is_proxy, op_vael_fs_is_ordinary_object, op_vael_fs_bytes, op_vael_fs_encode, op_vael_fs_decode, op_vael_fs_sync, op_vael_fs_submit, op_vael_fs_join, op_vael_fs_cancel, op_vael_fs_register]);
}

mod stub_10 {
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_capabilities() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_get_mode() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_set_mode() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_get_acl() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_set_acl() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_list_xattrs() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_get_xattr() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_set_xattr() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fs_acl_remove_xattr() {}
    deno_core::extension!(vaeljs_fs_acl, ops = [op_vael_fs_acl_capabilities, op_vael_fs_acl_get_mode, op_vael_fs_acl_set_mode, op_vael_fs_acl_get_acl, op_vael_fs_acl_set_acl, op_vael_fs_acl_list_xattrs, op_vael_fs_acl_get_xattr, op_vael_fs_acl_set_xattr, op_vael_fs_acl_remove_xattr]);
}

mod stub_11 {
    #[deno_core::op2(fast)]
    pub fn op_vael_os_release() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_parse_os_release() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_parse_system_version_plist() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_current() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_lookup() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_lookup_group() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_groups() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_is_elevated() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_current_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_lookup_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_lookup_group_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_user_groups_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_home() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_config() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_data() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_local_data() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_cache() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_state() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_runtime() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_temp() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_desktop() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_documents() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_downloads() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_pictures() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_special_folder() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_dirs_xdg() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_map() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_subscribe() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_next() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_dispose() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_wait_start() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_wait_join() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_wait_dispose() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_send() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_signals_raise() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_hostname() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_uptime() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_cpus() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_memory() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_disk_usage() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_loadavg() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_sysinfo_network_interfaces() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_proc_current() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_proc_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_proc_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_proc_find_by_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_proc_is_running() {}
    deno_core::extension!(vaeljs_os, ops = [op_vael_os_release, op_vael_os_parse_os_release, op_vael_os_parse_system_version_plist, op_vael_os_user_current, op_vael_os_user_lookup, op_vael_os_user_lookup_group, op_vael_os_user_groups, op_vael_os_user_is_elevated, op_vael_os_user_current_async, op_vael_os_user_lookup_async, op_vael_os_user_lookup_group_async, op_vael_os_user_groups_async, op_vael_os_dirs_home, op_vael_os_dirs_config, op_vael_os_dirs_data, op_vael_os_dirs_local_data, op_vael_os_dirs_cache, op_vael_os_dirs_state, op_vael_os_dirs_runtime, op_vael_os_dirs_temp, op_vael_os_dirs_desktop, op_vael_os_dirs_documents, op_vael_os_dirs_downloads, op_vael_os_dirs_pictures, op_vael_os_dirs_special_folder, op_vael_os_dirs_xdg, op_vael_os_signals_map, op_vael_os_signals_subscribe, op_vael_os_signals_next, op_vael_os_signals_dispose, op_vael_os_signals_wait_start, op_vael_os_signals_wait_join, op_vael_os_signals_wait_dispose, op_vael_os_signals_send, op_vael_os_signals_raise, op_vael_os_sysinfo_hostname, op_vael_os_sysinfo_uptime, op_vael_os_sysinfo_cpus, op_vael_os_sysinfo_memory, op_vael_os_sysinfo_disk_usage, op_vael_os_sysinfo_loadavg, op_vael_os_sysinfo_network_interfaces, op_vael_os_proc_current, op_vael_os_proc_list, op_vael_os_proc_get, op_vael_os_proc_find_by_name, op_vael_os_proc_is_running]);
}

mod stub_12 {
    #[deno_core::op2(fast)]
    pub fn op_vael_path_is_windows() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_path_cwd() {}
    deno_core::extension!(vaeljs_path, ops = [op_vael_path_is_windows, op_vael_path_cwd]);
}

mod stub_13 {
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_connect_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_exec() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_exec_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_decode_output() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_close_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_is_closed() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_stat() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_memory() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_memory_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_stat_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_read_dir() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_read_dir_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_mkdir() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_mkdir_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_remove_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_rmdir() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_rmdir_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_upload() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_upload_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_download() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_ssh_sftp_download_sync() {}
    deno_core::extension!(vaeljs_ssh, ops = [op_vael_ssh_connect, op_vael_ssh_connect_sync, op_vael_ssh_exec, op_vael_ssh_exec_sync, op_vael_ssh_decode_output, op_vael_ssh_close, op_vael_ssh_close_sync, op_vael_ssh_is_closed, op_vael_ssh_sftp_stat, op_vael_ssh_sftp_memory, op_vael_ssh_sftp_memory_sync, op_vael_ssh_sftp_stat_sync, op_vael_ssh_sftp_read_dir, op_vael_ssh_sftp_read_dir_sync, op_vael_ssh_sftp_mkdir, op_vael_ssh_sftp_mkdir_sync, op_vael_ssh_sftp_remove, op_vael_ssh_sftp_remove_sync, op_vael_ssh_sftp_rmdir, op_vael_ssh_sftp_rmdir_sync, op_vael_ssh_sftp_upload, op_vael_ssh_sftp_upload_sync, op_vael_ssh_sftp_download, op_vael_ssh_sftp_download_sync]);
}

mod stub_14 {
    #[deno_core::op2(fast)]
    pub fn op_vael_stdio_copy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_stdio_view_length() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_stdio_slice() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_stdio_write() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_stdio_write_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_stdio_read() {}
    deno_core::extension!(vaeljs_stdio, ops = [op_vael_stdio_copy, op_vael_stdio_view_length, op_vael_stdio_slice, op_vael_stdio_write, op_vael_stdio_write_bytes, op_vael_stdio_read]);
}

mod stub_15 {
    #[deno_core::op2(fast)]
    pub fn op_vael_uuid_v4() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_uuid_v7() {}
    deno_core::extension!(vaeljs_uuid, ops = [op_vael_uuid_v4, op_vael_uuid_v7]);
}

mod stub_16 {
    #[deno_core::op2(fast)]
    pub fn op_web_encode_utf8() {}
    #[deno_core::op2(fast)]
    pub fn op_web_decode_utf8() {}
    #[deno_core::op2(fast)]
    pub fn op_web_url_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_web_url_update() {}
    #[deno_core::op2(fast)]
    pub fn op_web_random_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_web_digest() {}
    #[deno_core::op2(fast)]
    pub fn op_web_hmac() {}
    #[deno_core::op2(fast)]
    pub fn op_web_verify_hmac() {}
    #[deno_core::op2(fast)]
    pub fn op_web_url_pattern_source() {}
    deno_core::extension!(vaeljs_web_platform, ops = [op_web_encode_utf8, op_web_decode_utf8, op_web_url_parse, op_web_url_update, op_web_random_bytes, op_web_digest, op_web_hmac, op_web_verify_hmac, op_web_url_pattern_source]);
}

mod stub_17 {
    #[deno_core::op2(fast)]
    pub fn op_vael_permissions_call() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_permissions_lock() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_permissions_seal() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_permissions_is_locked() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_permissions_is_sealed() {}
    deno_core::extension!(vaeljs_permissions_api, ops = [op_vael_permissions_call, op_vael_permissions_lock, op_vael_permissions_seal, op_vael_permissions_is_locked, op_vael_permissions_is_sealed]);
}

mod stub_18 {
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_detect_format() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_pack_bytes_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_unpack_bytes_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_read_entry_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_read_entry() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_extract_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_extract() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_create_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_archive_create() {}
    deno_core::extension!(vaeljs_archive, ops = [op_vael_archive_detect_format, op_vael_archive_pack_bytes_sync, op_vael_archive_unpack_bytes_sync, op_vael_archive_list_sync, op_vael_archive_list, op_vael_archive_read_entry_sync, op_vael_archive_read_entry, op_vael_archive_extract_sync, op_vael_archive_extract, op_vael_archive_create_sync, op_vael_archive_create]);
}

mod stub_19 {
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_call() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_open() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_open_file() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_open_handle() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_to_bytes_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_to_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_save_bound() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_save_as() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_keepass_reveal_attachment() {}
    deno_core::extension!(vaeljs_keepass, ops = [op_vael_keepass_call, op_vael_keepass_open, op_vael_keepass_open_file, op_vael_keepass_open_handle, op_vael_keepass_to_bytes_sync, op_vael_keepass_to_bytes, op_vael_keepass_save_bound, op_vael_keepass_save_as, op_vael_keepass_reveal_attachment]);
}

mod stub_20 {
    #[deno_core::op2(fast)]
    pub fn op_vael_db_open() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_open_sqlite() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_execute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_one() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_close_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_is_proxy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_abort_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_begin() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_execute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_query() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_query_one() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_commit() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_rollback() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_tx_savepoint() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_to_sql() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_compile() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_execute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_all() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_first() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_strict_one() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_one_cardinality() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_query_exists() {}
    deno_core::extension!(vaeljs_db, ops = [op_vael_db_open, op_vael_db_open_sqlite, op_vael_db_execute, op_vael_db_query, op_vael_db_query_one, op_vael_db_close, op_vael_db_close_sync, op_vael_db_is_proxy, op_vael_db_tx_abort_sync, op_vael_db_tx_begin, op_vael_db_tx_execute, op_vael_db_tx_query, op_vael_db_tx_query_one, op_vael_db_tx_commit, op_vael_db_tx_rollback, op_vael_db_tx_savepoint, op_vael_db_query_to_sql, op_vael_db_compile, op_vael_db_query_execute, op_vael_db_query_all, op_vael_db_query_first, op_vael_db_query_strict_one, op_vael_db_query_one_cardinality, op_vael_db_query_exists]);
}

mod stub_21 {
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_load() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_prepare() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_baseline() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_plan() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_up() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_down() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_verify() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_reconcile() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_db_migrate_flatten() {}
    deno_core::extension!(vaeljs_db_migrate, ops = [op_vael_db_migrate_load, op_vael_db_migrate_prepare, op_vael_db_migrate_baseline, op_vael_db_migrate_status, op_vael_db_migrate_plan, op_vael_db_migrate_up, op_vael_db_migrate_down, op_vael_db_migrate_verify, op_vael_db_migrate_reconcile, op_vael_db_migrate_flatten]);
}

mod stub_22 {
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_parse_document() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_stringify_pairs() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_length() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_source() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_at() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_nodes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_has() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_set() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_keys() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_comments() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_add_blank() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_add_comment() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_add_inline_comment() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_add_variable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_add_exported_variable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_merge() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_first_invalid() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_to_pairs() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_to_string() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_to_exports() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_dotenv_doc_release() {}
    deno_core::extension!(vaeljs_dotenv, ops = [op_vael_dotenv_parse, op_vael_dotenv_parse_document, op_vael_dotenv_stringify_pairs, op_vael_dotenv_doc_create, op_vael_dotenv_doc_length, op_vael_dotenv_doc_source, op_vael_dotenv_doc_at, op_vael_dotenv_doc_nodes, op_vael_dotenv_doc_get, op_vael_dotenv_doc_has, op_vael_dotenv_doc_set, op_vael_dotenv_doc_remove, op_vael_dotenv_doc_keys, op_vael_dotenv_doc_comments, op_vael_dotenv_doc_add_blank, op_vael_dotenv_doc_add_comment, op_vael_dotenv_doc_add_inline_comment, op_vael_dotenv_doc_add_variable, op_vael_dotenv_doc_add_exported_variable, op_vael_dotenv_doc_merge, op_vael_dotenv_doc_first_invalid, op_vael_dotenv_doc_to_pairs, op_vael_dotenv_doc_to_string, op_vael_dotenv_doc_to_exports, op_vael_dotenv_doc_release]);
}

mod stub_23 {
    #[deno_core::op2(fast)]
    pub fn op_vael_config_load() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_config_load_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_config_providers() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_config_is_proxy() {}
    deno_core::extension!(vaeljs_config, ops = [op_vael_config_load, op_vael_config_load_async, op_vael_config_providers, op_vael_config_is_proxy]);
}

mod stub_24 {
    #[deno_core::op2(fast)]
    pub fn op_vael_env_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_set() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_has() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_to_object() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_merge() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_union() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_home() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_hostname() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_shell() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_os() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_user() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_set_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_split_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_join_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_prepend_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_append_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_has_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_remove_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_replace_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_parse_template() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_exec_command_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_exec_command_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_set() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_unset() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_path_prepend() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_path_append() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_render() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_env_diff_release() {}
    deno_core::extension!(vaeljs_env, ops = [op_vael_env_get, op_vael_env_set, op_vael_env_has, op_vael_env_remove, op_vael_env_to_object, op_vael_env_merge, op_vael_env_union, op_vael_env_home, op_vael_env_hostname, op_vael_env_shell, op_vael_env_os, op_vael_env_user, op_vael_env_path, op_vael_env_set_path, op_vael_env_split_path, op_vael_env_join_path, op_vael_env_prepend_path, op_vael_env_append_path, op_vael_env_has_path, op_vael_env_remove_path, op_vael_env_replace_path, op_vael_env_parse_template, op_vael_env_exec_command_sync, op_vael_env_exec_command_async, op_vael_env_diff_create, op_vael_env_diff_set, op_vael_env_diff_unset, op_vael_env_diff_path_prepend, op_vael_env_diff_path_append, op_vael_env_diff_render, op_vael_env_diff_release]);
}

mod stub_25 {
    #[deno_core::op2(fast)]
    pub fn op_vael_ansi_fmt_get_env() {}
    deno_core::extension!(vaeljs_ansi_fmt_env, ops = [op_vael_ansi_fmt_get_env]);
}

mod stub_26 {
    #[deno_core::op2(fast)]
    pub fn op_vael_ansi_is_stdout_tty() {}
    deno_core::extension!(vaeljs_ansi, ops = [op_vael_ansi_is_stdout_tty]);
}

mod stub_27 {
    #[deno_core::op2(fast)]
    pub fn op_vael_fmt_write_stdout() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fmt_write_stderr() {}
    deno_core::extension!(vaeljs_fmt, ops = [op_vael_fmt_write_stdout, op_vael_fmt_write_stderr]);
}

mod stub_28 {
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_is_proxy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_program() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_arg() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_args() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_cwd() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_env_entry() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_envs() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_env_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_stdin() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_stdio() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_timeout() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_max_output() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_signal() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_validate_kill_grace() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_parse_command_options() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_parse_path_finder_options() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_is_executable_file() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_env_var() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_expand_env_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_platform() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_output_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_output_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_status_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_decode_utf8_lossy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_spawn() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_write_stdin() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_close_stdin() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_begin_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_end_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_cancel_op() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_read_stdout() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_read_stderr() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_kill() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_try_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_output() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_child_dispose() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_clone_budgeted_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_which_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_which_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_which_all_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_which_all_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_lock_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_lock_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_lock_unlock() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_split_command_line() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_script_validate() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_script_output_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_script_output_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_script_begin_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_script_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_script_end_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_runner_preview() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_runner_output_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_runner_output_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_runner_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_runner_status_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_exec_runner_spawn() {}
    deno_core::extension!(vaeljs_exec, ops = [op_vael_exec_is_proxy, op_vael_exec_validate_program, op_vael_exec_validate_arg, op_vael_exec_validate_args, op_vael_exec_validate_cwd, op_vael_exec_validate_env_entry, op_vael_exec_validate_envs, op_vael_exec_validate_env_remove, op_vael_exec_validate_stdin, op_vael_exec_validate_stdio, op_vael_exec_validate_timeout, op_vael_exec_validate_max_output, op_vael_exec_validate_signal, op_vael_exec_validate_kill_grace, op_vael_exec_parse_command_options, op_vael_exec_parse_path_finder_options, op_vael_exec_is_executable_file, op_vael_exec_env_var, op_vael_exec_expand_env_path, op_vael_exec_platform, op_vael_exec_output_sync, op_vael_exec_output_async, op_vael_exec_status_sync, op_vael_exec_status_async, op_vael_exec_decode_utf8_lossy, op_vael_exec_spawn, op_vael_exec_child_write_stdin, op_vael_exec_child_close_stdin, op_vael_exec_child_cancel, op_vael_exec_child_begin_cancel, op_vael_exec_child_end_cancel, op_vael_exec_child_cancel_op, op_vael_exec_child_read_stdout, op_vael_exec_child_read_stderr, op_vael_exec_child_kill, op_vael_exec_child_try_wait, op_vael_exec_child_wait, op_vael_exec_child_output, op_vael_exec_child_dispose, op_vael_exec_clone_budgeted_bytes, op_vael_exec_which_sync, op_vael_exec_which_async, op_vael_exec_which_all_sync, op_vael_exec_which_all_async, op_vael_exec_lock_sync, op_vael_exec_lock_async, op_vael_exec_lock_unlock, op_vael_exec_split_command_line, op_vael_exec_script_validate, op_vael_exec_script_output_sync, op_vael_exec_script_output_async, op_vael_exec_script_begin_cancel, op_vael_exec_script_cancel, op_vael_exec_script_end_cancel, op_vael_exec_runner_preview, op_vael_exec_runner_output_sync, op_vael_exec_runner_output_async, op_vael_exec_runner_status_sync, op_vael_exec_runner_status_async, op_vael_exec_runner_spawn]);
}

mod stub_29 {
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_is_proxy() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_download_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_download_start() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_download_next() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_download_timed_out() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_download_ack() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_download_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_decode_utf8() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_cancel_token() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_fetch_cancel_close() {}
    deno_core::extension!(vaeljs_fetch, ops = [op_vael_fetch_is_proxy, op_vael_fetch_sync, op_vael_fetch_async, op_vael_fetch_download_sync, op_vael_fetch_download_start, op_vael_fetch_download_next, op_vael_fetch_download_timed_out, op_vael_fetch_download_ack, op_vael_fetch_download_close, op_vael_fetch_decode_utf8, op_vael_fetch_cancel_token, op_vael_fetch_cancel, op_vael_fetch_cancel_close]);
}

mod stub_30 {
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_call() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_call_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_stream_open() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_stream_read() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_stream_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_env_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_s3_is_proxy() {}
    deno_core::extension!(vaeljs_s3, ops = [op_vael_s3_call, op_vael_s3_call_async, op_vael_s3_cancel, op_vael_s3_stream_open, op_vael_s3_stream_read, op_vael_s3_stream_close, op_vael_s3_env_get, op_vael_s3_is_proxy]);
}

mod stub_31 {
    #[deno_core::op2(fast)]
    pub fn op_vael_html_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_parse_fragment() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_dispose() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_is_disposed() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_title() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_head() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_body() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_document_element() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_base_uri() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_outer_html() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_text_content() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_query_selector() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_query_selector_all() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_get_element_by_id() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_get_elements_by_tag_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_doc_get_elements_by_class_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_tag_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_local_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_id() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_set_id() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_class_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_set_class_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_dataset() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_text_content() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_own_text() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_inner_html() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_outer_html() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_parent_element() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_children() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_first_element_child() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_last_element_child() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_next_element_sibling() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_previous_element_sibling() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_get_attribute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_set_attribute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_remove_attribute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_has_attribute() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_get_attribute_names() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_resolve_url() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_query_selector() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_query_selector_all() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_get_elements_by_tag_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_get_elements_by_class_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_closest() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_matches() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_replace_with() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_append() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_prepend() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_append_text() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_prepend_text() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_set_text_content() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_el_resolve_safe_url() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_class_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_class_list_contains() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_class_list_add() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_class_list_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_class_list_toggle() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_html_class_list_replace() {}
    deno_core::extension!(vaeljs_html, ops = [op_vael_html_parse, op_vael_html_parse_fragment, op_vael_html_doc_dispose, op_vael_html_doc_is_disposed, op_vael_html_doc_title, op_vael_html_doc_head, op_vael_html_doc_body, op_vael_html_doc_document_element, op_vael_html_doc_base_uri, op_vael_html_doc_outer_html, op_vael_html_doc_text_content, op_vael_html_doc_query_selector, op_vael_html_doc_query_selector_all, op_vael_html_doc_get_element_by_id, op_vael_html_doc_get_elements_by_tag_name, op_vael_html_doc_get_elements_by_class_name, op_vael_html_el_tag_name, op_vael_html_el_local_name, op_vael_html_el_id, op_vael_html_el_set_id, op_vael_html_el_class_name, op_vael_html_el_set_class_name, op_vael_html_el_dataset, op_vael_html_el_text_content, op_vael_html_el_own_text, op_vael_html_el_inner_html, op_vael_html_el_outer_html, op_vael_html_el_parent_element, op_vael_html_el_children, op_vael_html_el_first_element_child, op_vael_html_el_last_element_child, op_vael_html_el_next_element_sibling, op_vael_html_el_previous_element_sibling, op_vael_html_el_get_attribute, op_vael_html_el_set_attribute, op_vael_html_el_remove_attribute, op_vael_html_el_has_attribute, op_vael_html_el_get_attribute_names, op_vael_html_el_resolve_url, op_vael_html_el_query_selector, op_vael_html_el_query_selector_all, op_vael_html_el_get_elements_by_tag_name, op_vael_html_el_get_elements_by_class_name, op_vael_html_el_closest, op_vael_html_el_matches, op_vael_html_el_remove, op_vael_html_el_replace_with, op_vael_html_el_append, op_vael_html_el_prepend, op_vael_html_el_append_text, op_vael_html_el_prepend_text, op_vael_html_el_set_text_content, op_vael_html_el_resolve_safe_url, op_vael_html_class_list, op_vael_html_class_list_contains, op_vael_html_class_list_add, op_vael_html_class_list_remove, op_vael_html_class_list_toggle, op_vael_html_class_list_replace]);
}

mod stub_32 {
    #[deno_core::op2(fast)]
    pub fn op_vael_http_default_max_body_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_monotonic_ms() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_random_id() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_router_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_router_add() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_router_match() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_router_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_static_open() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_static_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_static_resolve() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_parse_cookies() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_format_set_cookie() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_validate_header() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_encode_utf8() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_decode_utf8() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_parse_query() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_listen() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_next_request() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_next_request_data() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_take_request() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_respond() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_stop_accept() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_drain() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_abort_request() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_is_disconnected() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_wait_disconnect() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_http_cancel_disconnect_wait() {}
    deno_core::extension!(vaeljs_http, ops = [op_vael_http_default_max_body_bytes, op_vael_http_monotonic_ms, op_vael_http_random_id, op_vael_http_router_create, op_vael_http_router_add, op_vael_http_router_match, op_vael_http_router_close, op_vael_http_static_open, op_vael_http_static_close, op_vael_http_static_resolve, op_vael_http_parse_cookies, op_vael_http_format_set_cookie, op_vael_http_validate_header, op_vael_http_encode_utf8, op_vael_http_decode_utf8, op_vael_http_parse_query, op_vael_http_listen, op_vael_http_next_request, op_vael_http_next_request_data, op_vael_http_take_request, op_vael_http_respond, op_vael_http_close, op_vael_http_stop_accept, op_vael_http_drain, op_vael_http_abort_request, op_vael_http_is_disconnected, op_vael_http_wait_disconnect, op_vael_http_cancel_disconnect_wait]);
}

mod stub_33 {
    #[deno_core::op2(fast)]
    pub fn op_vael_monotonic_now_ms() {}
    deno_core::extension!(vaeljs_resilience_clock, ops = [op_vael_monotonic_now_ms]);
}

mod stub_34 {
    #[deno_core::op2(fast)]
    pub fn op_vael_template_register_disallowed_protos() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_render() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_compile() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_compiled_render() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_set_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_set_add() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_set_render() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_set_names() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_escape_html() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_release() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_template_set_release() {}
    deno_core::extension!(vaeljs_template, ops = [op_vael_template_register_disallowed_protos, op_vael_template_render, op_vael_template_compile, op_vael_template_compiled_render, op_vael_template_set_create, op_vael_template_set_add, op_vael_template_set_render, op_vael_template_set_names, op_vael_template_escape_html, op_vael_template_release, op_vael_template_set_release]);
}

mod stub_35 {
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_uid() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_euid() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_gid() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_egid() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_groups_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_groups() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_get_passwd_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_get_passwd() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_get_group_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_get_group() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_user_umask() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_signals_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_signals_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_signals_number() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_signals_name() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_signals_kill() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_signals_raise() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_rlimit_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_rlimit_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_unix_rlimit_set() {}
    deno_core::extension!(vaeljs_unix, ops = [op_vael_unix_user_is_available, op_vael_unix_user_uid, op_vael_unix_user_euid, op_vael_unix_user_gid, op_vael_unix_user_egid, op_vael_unix_user_groups_sync, op_vael_unix_user_groups, op_vael_unix_user_get_passwd_sync, op_vael_unix_user_get_passwd, op_vael_unix_user_get_group_sync, op_vael_unix_user_get_group, op_vael_unix_user_umask, op_vael_unix_signals_is_available, op_vael_unix_signals_list, op_vael_unix_signals_number, op_vael_unix_signals_name, op_vael_unix_signals_kill, op_vael_unix_signals_raise, op_vael_unix_rlimit_is_available, op_vael_unix_rlimit_get, op_vael_unix_rlimit_set]);
}

mod stub_36 {
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_probe() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_probe_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_get_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_get_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_get_secret_string_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_get_secret_string() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_save_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_save_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_remove_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_remove_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_list_secrets_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_list_secrets() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_list_accounts_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_libsecret_list_accounts() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_get_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_get_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_get_secret_string_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_get_secret_string() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_save_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_save_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_remove_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_remove_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_list_keys_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_list_keys() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_set_timeout_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_keyring_set_timeout() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_mounts_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_mounts_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_mounts_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_mounts_find_mount_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_mounts_find_mount() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_mounts_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_notify_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_notify() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_notify_raw_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_notify_raw() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_ready_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_ready() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_reloading_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_reloading() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_stopping_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_stopping() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_notify_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_notify_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_watchdog_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_watchdog() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_watchdog_usec() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_unit_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_unit_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_is_active_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_is_active() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_is_enabled_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_is_enabled() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_start_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_start() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_stop_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_stop() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_restart_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_restart() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_reload_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_reload() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_enable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_enable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_disable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_disable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_daemon_reload_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_daemon_reload() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_parse_show() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_linux_systemd_parse_list() {}
    deno_core::extension!(vaeljs_linux, ops = [op_vael_linux_libsecret_is_available, op_vael_linux_libsecret_probe, op_vael_linux_libsecret_probe_async, op_vael_linux_libsecret_get_secret_sync, op_vael_linux_libsecret_get_secret, op_vael_linux_libsecret_get_secret_string_sync, op_vael_linux_libsecret_get_secret_string, op_vael_linux_libsecret_save_secret_sync, op_vael_linux_libsecret_save_secret, op_vael_linux_libsecret_remove_secret_sync, op_vael_linux_libsecret_remove_secret, op_vael_linux_libsecret_list_secrets_sync, op_vael_linux_libsecret_list_secrets, op_vael_linux_libsecret_list_accounts_sync, op_vael_linux_libsecret_list_accounts, op_vael_linux_keyring_is_available, op_vael_linux_keyring_get_secret_sync, op_vael_linux_keyring_get_secret, op_vael_linux_keyring_get_secret_string_sync, op_vael_linux_keyring_get_secret_string, op_vael_linux_keyring_save_secret_sync, op_vael_linux_keyring_save_secret, op_vael_linux_keyring_remove_secret_sync, op_vael_linux_keyring_remove_secret, op_vael_linux_keyring_list_keys_sync, op_vael_linux_keyring_list_keys, op_vael_linux_keyring_set_timeout_sync, op_vael_linux_keyring_set_timeout, op_vael_linux_mounts_is_available, op_vael_linux_mounts_list_sync, op_vael_linux_mounts_list, op_vael_linux_mounts_find_mount_sync, op_vael_linux_mounts_find_mount, op_vael_linux_mounts_parse, op_vael_linux_systemd_is_available, op_vael_linux_systemd_notify_sync, op_vael_linux_systemd_notify, op_vael_linux_systemd_notify_raw_sync, op_vael_linux_systemd_notify_raw, op_vael_linux_systemd_ready_sync, op_vael_linux_systemd_ready, op_vael_linux_systemd_reloading_sync, op_vael_linux_systemd_reloading, op_vael_linux_systemd_stopping_sync, op_vael_linux_systemd_stopping, op_vael_linux_systemd_notify_status_sync, op_vael_linux_systemd_notify_status, op_vael_linux_systemd_watchdog_sync, op_vael_linux_systemd_watchdog, op_vael_linux_systemd_watchdog_usec, op_vael_linux_systemd_list_sync, op_vael_linux_systemd_list, op_vael_linux_systemd_unit_status_sync, op_vael_linux_systemd_unit_status, op_vael_linux_systemd_is_active_sync, op_vael_linux_systemd_is_active, op_vael_linux_systemd_is_enabled_sync, op_vael_linux_systemd_is_enabled, op_vael_linux_systemd_start_sync, op_vael_linux_systemd_start, op_vael_linux_systemd_stop_sync, op_vael_linux_systemd_stop, op_vael_linux_systemd_restart_sync, op_vael_linux_systemd_restart, op_vael_linux_systemd_reload_sync, op_vael_linux_systemd_reload, op_vael_linux_systemd_enable_sync, op_vael_linux_systemd_enable, op_vael_linux_systemd_disable_sync, op_vael_linux_systemd_disable, op_vael_linux_systemd_daemon_reload_sync, op_vael_linux_systemd_daemon_reload, op_vael_linux_systemd_parse_show, op_vael_linux_systemd_parse_list]);
}

mod stub_37 {
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_get_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_get_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_get_secret_string_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_get_secret_string() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_save_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_save_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_remove_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_remove_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_list_secrets_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_list_secrets() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_list_accounts_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_keychain_list_accounts() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_bootstrap_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_bootstrap() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_bootout_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_bootout() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_kickstart_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_kickstart() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_enable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_enable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_disable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_disable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_render_plist() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_parse_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_launchd_parse_print() {}
    deno_core::extension!(vaeljs_darwin, ops = [op_vael_darwin_keychain_is_available, op_vael_darwin_keychain_get_secret_sync, op_vael_darwin_keychain_get_secret, op_vael_darwin_keychain_get_secret_string_sync, op_vael_darwin_keychain_get_secret_string, op_vael_darwin_keychain_save_secret_sync, op_vael_darwin_keychain_save_secret, op_vael_darwin_keychain_remove_secret_sync, op_vael_darwin_keychain_remove_secret, op_vael_darwin_keychain_list_secrets_sync, op_vael_darwin_keychain_list_secrets, op_vael_darwin_keychain_list_accounts_sync, op_vael_darwin_keychain_list_accounts, op_vael_darwin_launchd_is_available, op_vael_darwin_launchd_list_sync, op_vael_darwin_launchd_list, op_vael_darwin_launchd_status_sync, op_vael_darwin_launchd_status, op_vael_darwin_launchd_bootstrap_sync, op_vael_darwin_launchd_bootstrap, op_vael_darwin_launchd_bootout_sync, op_vael_darwin_launchd_bootout, op_vael_darwin_launchd_kickstart_sync, op_vael_darwin_launchd_kickstart, op_vael_darwin_launchd_enable_sync, op_vael_darwin_launchd_enable, op_vael_darwin_launchd_disable_sync, op_vael_darwin_launchd_disable, op_vael_darwin_launchd_render_plist, op_vael_darwin_launchd_parse_list, op_vael_darwin_launchd_parse_print]);
}

mod stub_38 {
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_parse_xml() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_parse_binary() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_stringify_xml() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_encode_binary() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_read_file_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_read_file() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_write_xml_file_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_write_xml_file() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_write_binary_file_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_darwin_plist_write_binary_file() {}
    deno_core::extension!(vaeljs_darwin_plist, ops = [op_vael_darwin_plist_is_available, op_vael_darwin_plist_parse, op_vael_darwin_plist_parse_xml, op_vael_darwin_plist_parse_binary, op_vael_darwin_plist_stringify_xml, op_vael_darwin_plist_encode_binary, op_vael_darwin_plist_read_file_sync, op_vael_darwin_plist_read_file, op_vael_darwin_plist_write_xml_file_sync, op_vael_darwin_plist_write_xml_file, op_vael_darwin_plist_write_binary_file_sync, op_vael_darwin_plist_write_binary_file]);
}

mod stub_39 {
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_is_jailed() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_current_jid() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_get_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_jails_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_start_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_start() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_stop_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_stop() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_restart_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_restart() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_reload_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_reload() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_enable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_enable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_disable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_disable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_is_active_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_is_active() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_is_enabled_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_is_enabled() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_rcvar_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_rcvar() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_get_sysrc_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_get_sysrc() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_set_sysrc_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_set_sysrc() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_parse_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_parse_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_freebsd_rc_parse_rcvar() {}
    deno_core::extension!(vaeljs_freebsd, ops = [op_vael_freebsd_jails_is_available, op_vael_freebsd_jails_is_jailed, op_vael_freebsd_jails_current_jid, op_vael_freebsd_jails_list_sync, op_vael_freebsd_jails_list, op_vael_freebsd_jails_get_sync, op_vael_freebsd_jails_get, op_vael_freebsd_jails_parse, op_vael_freebsd_rc_is_available, op_vael_freebsd_rc_list_sync, op_vael_freebsd_rc_list, op_vael_freebsd_rc_status_sync, op_vael_freebsd_rc_status, op_vael_freebsd_rc_start_sync, op_vael_freebsd_rc_start, op_vael_freebsd_rc_stop_sync, op_vael_freebsd_rc_stop, op_vael_freebsd_rc_restart_sync, op_vael_freebsd_rc_restart, op_vael_freebsd_rc_reload_sync, op_vael_freebsd_rc_reload, op_vael_freebsd_rc_enable_sync, op_vael_freebsd_rc_enable, op_vael_freebsd_rc_disable_sync, op_vael_freebsd_rc_disable, op_vael_freebsd_rc_is_active_sync, op_vael_freebsd_rc_is_active, op_vael_freebsd_rc_is_enabled_sync, op_vael_freebsd_rc_is_enabled, op_vael_freebsd_rc_rcvar_sync, op_vael_freebsd_rc_rcvar, op_vael_freebsd_rc_get_sysrc_sync, op_vael_freebsd_rc_get_sysrc, op_vael_freebsd_rc_set_sysrc_sync, op_vael_freebsd_rc_set_sysrc, op_vael_freebsd_rc_parse_list, op_vael_freebsd_rc_parse_status, op_vael_freebsd_rc_parse_rcvar]);
}

mod stub_40 {
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_is_available_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_wipe_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_get_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_get_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_get_secret_string_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_get_secret_string() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_save_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_save_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_remove_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_remove_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_list_secrets_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_list_secrets() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_list_accounts_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_keyring_list_accounts() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_is_active_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_is_active() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_is_enabled_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_is_enabled() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_start_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_start() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_stop_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_stop() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_restart_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_restart() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_reload_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_reload() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_enable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_enable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_disable_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_os_service_disable() {}
    deno_core::extension!(vaeljs_os_facades, ops = [op_vael_os_keyring_is_available, op_vael_os_keyring_is_available_async, op_vael_os_keyring_wipe_secret, op_vael_os_keyring_get_secret_sync, op_vael_os_keyring_get_secret, op_vael_os_keyring_get_secret_string_sync, op_vael_os_keyring_get_secret_string, op_vael_os_keyring_save_secret_sync, op_vael_os_keyring_save_secret, op_vael_os_keyring_remove_secret_sync, op_vael_os_keyring_remove_secret, op_vael_os_keyring_list_secrets_sync, op_vael_os_keyring_list_secrets, op_vael_os_keyring_list_accounts_sync, op_vael_os_keyring_list_accounts, op_vael_os_service_is_available, op_vael_os_service_list_sync, op_vael_os_service_list, op_vael_os_service_status_sync, op_vael_os_service_status, op_vael_os_service_is_active_sync, op_vael_os_service_is_active, op_vael_os_service_is_enabled_sync, op_vael_os_service_is_enabled, op_vael_os_service_start_sync, op_vael_os_service_start, op_vael_os_service_stop_sync, op_vael_os_service_stop, op_vael_os_service_restart_sync, op_vael_os_service_restart, op_vael_os_service_reload_sync, op_vael_os_service_reload, op_vael_os_service_enable_sync, op_vael_os_service_enable, op_vael_os_service_disable_sync, op_vael_os_service_disable]);
}

mod stub_41 {
    #[deno_core::op2(fast)]
    pub fn op_vael_sys_gate() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_sys_gate_kill() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_sys_gate_fs() {}
    deno_core::extension!(vaeljs_platform_gate, ops = [op_vael_sys_gate, op_vael_sys_gate_kill, op_vael_sys_gate_fs]);
}

mod stub_42 {
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_get_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_get_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_get_secret_string() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_get_secret_string_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_save_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_save_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_remove_secret() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_remove_secret_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_list_secrets() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_list_secrets_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_list_accounts() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_cred_list_accounts_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_parse_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_get_value() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_get_value_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_set_value() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_set_value_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_delete_value() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_delete_value_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_delete_key() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_delete_key_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_delete_tree() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_delete_tree_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_list_keys() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_list_keys_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_list_values() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_list_values_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_stat_key() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_stat_key_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_open_key() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_open_key_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_create_key() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_create_key_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_get_value() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_get_value_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_set_value() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_set_value_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_delete_value() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_delete_value_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_list_keys() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_list_keys_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_list_values() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_list_values_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_stat() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_stat_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_reg_key_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_get_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_set() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_set_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_set_expand() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_set_expand_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_remove() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_remove_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_get_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_get_path_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_append_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_append_path_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_prepend_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_prepend_path_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_remove_path() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_remove_path_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_broadcast() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_env_broadcast_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_list_users() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_list_users_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_get_user() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_get_user_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_create_user() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_create_user_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_update_user() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_update_user_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_delete_user() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_delete_user_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_list_groups() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_list_groups_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_get_group() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_get_group_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_create_group() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_create_group_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_delete_group() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_delete_group_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_list_group_members() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_list_group_members_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_add_group_member() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_add_group_member_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_remove_group_member() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_acct_remove_group_member_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_shortcut_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_shortcut_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_shortcut_create_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_shortcut_read() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_shortcut_read_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_status() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_status_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_config() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_config_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_start() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_start_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_stop() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_stop_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_restart() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_restart_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_create() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_create_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_delete() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_delete_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_set_start_type() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_set_start_type_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_wait_for_state() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_svc_wait_for_state_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_build_xml() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_parse_xml() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_list() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_list_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_get_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_register() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_register_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_register_xml() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_register_xml_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_delete() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_delete_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_run() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_run_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_stop() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_stop_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_set_enabled() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_sched_set_enabled_sync() {}
    deno_core::extension!(vaeljs_win32, ops = [op_vael_win32_cred_is_available, op_vael_win32_cred_get_secret, op_vael_win32_cred_get_secret_sync, op_vael_win32_cred_get_secret_string, op_vael_win32_cred_get_secret_string_sync, op_vael_win32_cred_save_secret, op_vael_win32_cred_save_secret_sync, op_vael_win32_cred_remove_secret, op_vael_win32_cred_remove_secret_sync, op_vael_win32_cred_list_secrets, op_vael_win32_cred_list_secrets_sync, op_vael_win32_cred_list_accounts, op_vael_win32_cred_list_accounts_sync, op_vael_win32_reg_is_available, op_vael_win32_reg_parse_path, op_vael_win32_reg_get_value, op_vael_win32_reg_get_value_sync, op_vael_win32_reg_set_value, op_vael_win32_reg_set_value_sync, op_vael_win32_reg_delete_value, op_vael_win32_reg_delete_value_sync, op_vael_win32_reg_delete_key, op_vael_win32_reg_delete_key_sync, op_vael_win32_reg_delete_tree, op_vael_win32_reg_delete_tree_sync, op_vael_win32_reg_list_keys, op_vael_win32_reg_list_keys_sync, op_vael_win32_reg_list_values, op_vael_win32_reg_list_values_sync, op_vael_win32_reg_stat_key, op_vael_win32_reg_stat_key_sync, op_vael_win32_reg_open_key, op_vael_win32_reg_open_key_sync, op_vael_win32_reg_create_key, op_vael_win32_reg_create_key_sync, op_vael_win32_reg_key_get_value, op_vael_win32_reg_key_get_value_sync, op_vael_win32_reg_key_set_value, op_vael_win32_reg_key_set_value_sync, op_vael_win32_reg_key_delete_value, op_vael_win32_reg_key_delete_value_sync, op_vael_win32_reg_key_list_keys, op_vael_win32_reg_key_list_keys_sync, op_vael_win32_reg_key_list_values, op_vael_win32_reg_key_list_values_sync, op_vael_win32_reg_key_stat, op_vael_win32_reg_key_stat_sync, op_vael_win32_reg_key_close, op_vael_win32_env_is_available, op_vael_win32_env_get, op_vael_win32_env_get_sync, op_vael_win32_env_set, op_vael_win32_env_set_sync, op_vael_win32_env_set_expand, op_vael_win32_env_set_expand_sync, op_vael_win32_env_remove, op_vael_win32_env_remove_sync, op_vael_win32_env_list, op_vael_win32_env_list_sync, op_vael_win32_env_get_path, op_vael_win32_env_get_path_sync, op_vael_win32_env_append_path, op_vael_win32_env_append_path_sync, op_vael_win32_env_prepend_path, op_vael_win32_env_prepend_path_sync, op_vael_win32_env_remove_path, op_vael_win32_env_remove_path_sync, op_vael_win32_env_broadcast, op_vael_win32_env_broadcast_sync, op_vael_win32_acct_is_available, op_vael_win32_acct_list_users, op_vael_win32_acct_list_users_sync, op_vael_win32_acct_get_user, op_vael_win32_acct_get_user_sync, op_vael_win32_acct_create_user, op_vael_win32_acct_create_user_sync, op_vael_win32_acct_update_user, op_vael_win32_acct_update_user_sync, op_vael_win32_acct_delete_user, op_vael_win32_acct_delete_user_sync, op_vael_win32_acct_list_groups, op_vael_win32_acct_list_groups_sync, op_vael_win32_acct_get_group, op_vael_win32_acct_get_group_sync, op_vael_win32_acct_create_group, op_vael_win32_acct_create_group_sync, op_vael_win32_acct_delete_group, op_vael_win32_acct_delete_group_sync, op_vael_win32_acct_list_group_members, op_vael_win32_acct_list_group_members_sync, op_vael_win32_acct_add_group_member, op_vael_win32_acct_add_group_member_sync, op_vael_win32_acct_remove_group_member, op_vael_win32_acct_remove_group_member_sync, op_vael_win32_shortcut_is_available, op_vael_win32_shortcut_create, op_vael_win32_shortcut_create_sync, op_vael_win32_shortcut_read, op_vael_win32_shortcut_read_sync, op_vael_win32_svc_is_available, op_vael_win32_svc_list, op_vael_win32_svc_list_sync, op_vael_win32_svc_status, op_vael_win32_svc_status_sync, op_vael_win32_svc_config, op_vael_win32_svc_config_sync, op_vael_win32_svc_start, op_vael_win32_svc_start_sync, op_vael_win32_svc_stop, op_vael_win32_svc_stop_sync, op_vael_win32_svc_restart, op_vael_win32_svc_restart_sync, op_vael_win32_svc_create, op_vael_win32_svc_create_sync, op_vael_win32_svc_delete, op_vael_win32_svc_delete_sync, op_vael_win32_svc_set_start_type, op_vael_win32_svc_set_start_type_sync, op_vael_win32_svc_wait_for_state, op_vael_win32_svc_wait_for_state_sync, op_vael_win32_sched_is_available, op_vael_win32_sched_build_xml, op_vael_win32_sched_parse_xml, op_vael_win32_sched_list, op_vael_win32_sched_list_sync, op_vael_win32_sched_get, op_vael_win32_sched_get_sync, op_vael_win32_sched_register, op_vael_win32_sched_register_sync, op_vael_win32_sched_register_xml, op_vael_win32_sched_register_xml_sync, op_vael_win32_sched_delete, op_vael_win32_sched_delete_sync, op_vael_win32_sched_run, op_vael_win32_sched_run_sync, op_vael_win32_sched_stop, op_vael_win32_sched_stop_sync, op_vael_win32_sched_set_enabled, op_vael_win32_sched_set_enabled_sync]);
}

mod stub_43 {
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_is_available() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_can_verify_signature() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_read_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_read() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_verify_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_win32_pe_verify() {}
    deno_core::extension!(vaeljs_win32_pe, ops = [op_vael_win32_pe_is_available, op_vael_win32_pe_can_verify_signature, op_vael_win32_pe_parse, op_vael_win32_pe_read_sync, op_vael_win32_pe_read, op_vael_win32_pe_verify_sync, op_vael_win32_pe_verify]);
}

mod stub_44 {
    #[deno_core::op2(fast)]
    pub fn op_node_load_lazy_group() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sea_is_sea() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sea_get_asset_keys() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sea_get_raw_asset() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sea_asset_length() {}
    #[deno_core::op2(fast)]
    pub fn op_node_test_managed() {}
    #[deno_core::op2(fast)]
    pub fn op_node_test_on_entry_done() {}
    #[deno_core::op2(fast)]
    pub fn op_node_v8_heap() {}
    #[deno_core::op2(fast)]
    pub fn op_node_vm_check() {}
    #[deno_core::op2(fast)]
    pub fn op_node_vm_run() {}
    #[deno_core::op2(fast)]
    pub fn op_node_vm_compile_function() {}
    #[deno_core::op2(fast)]
    pub fn op_node_vm_call() {}
    #[deno_core::op2(fast)]
    pub fn op_node_v8_spaces() {}
    #[deno_core::op2(fast)]
    pub fn op_node_v8_code() {}
    #[deno_core::op2(fast)]
    pub fn op_node_v8_clone() {}
    #[deno_core::op2(fast)]
    pub fn op_node_v8_reader() {}
    #[deno_core::op2(fast)]
    pub fn op_node_v8_writer() {}
    #[deno_core::op2(fast)]
    pub fn op_node_load_worker_host() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_info() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_join() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_resolve() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_normalize() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_relative() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_dirname() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_basename() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_extname() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_parse() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_format() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_is_absolute() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_matches_glob() {}
    #[deno_core::op2(fast)]
    pub fn op_node_path_to_namespaced_path() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_info() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_type() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_machine() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_homedir() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_tmpdir() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_hostname() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_available_parallelism() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_release() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_dev_null() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_user_info() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_network_interfaces() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_cpus() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_totalmem() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_freemem() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_available_memory() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_uptime() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_loadavg() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_version() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_get_priority() {}
    #[deno_core::op2(fast)]
    pub fn op_node_os_set_priority() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_info() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_exec_path() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_write_stdout() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_write_stderr() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_cwd() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_chdir() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_get() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_get_one() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_gate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_list_gate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_set() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_delete() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_entries() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_hrtime_nanos() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_hrtime_millis() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_event_loop_idle_millis() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_epoch_millis() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_getuid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_geteuid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_getgid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_getegid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_getgroups() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_get_exit_code() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_set_exit_code() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_exit() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_hrtime_parts() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_env_version() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_ppid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_pid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_argv() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_argv0() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_exec_argv() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_umask() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_kill() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_setuid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_setuid_by_name() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_seteuid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_setgid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_setgid_by_name() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_setegid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_setgroups() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_initgroups() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_resource_usage() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_rss() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_abort() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_thread_cpu_usage() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_constrained_memory() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_dispatch_unhandled() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_read_stdin() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_write_stdout_string() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_write_stderr_string() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_register_lifecycle() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_signal_subscribe() {}
    #[deno_core::op2(fast)]
    pub fn op_node_process_signal_unsubscribe() {}
    #[deno_core::op2(fast)]
    pub fn op_node_reject_sab() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_encode() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_encode_utf16() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_compare() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_decode() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_decode_base64_bounded() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_byte_length() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_is_utf8() {}
    #[deno_core::op2(fast)]
    pub fn op_node_buffer_is_ascii() {}
    #[deno_core::op2(fast)]
    pub fn op_node_url_file_to_path() {}
    #[deno_core::op2(fast)]
    pub fn op_node_url_file_to_path_buffer() {}
    #[deno_core::op2(fast)]
    pub fn op_node_url_path_to_file() {}
    #[deno_core::op2(fast)]
    pub fn op_node_url_domain_to_ascii() {}
    #[deno_core::op2(fast)]
    pub fn op_node_url_domain_to_unicode() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_read_file_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_permission_gate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_permission_gate_fd() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_write_file_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_exists_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_stat_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_stat_sync_flat() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_stat_async_flat() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readdir_names_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readdir_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readdir_recursive_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_utimes_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_mkdir_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_rm_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_unlink_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_rename_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_copy_file_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_realpath_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_mkdtemp_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_mkstemp_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_open_constants() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_open_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_read_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_write_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_close_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fstat_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fsync_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_ftruncate_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_truncate_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_access_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_symlink_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readlink_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_chmod_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_cp_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_link_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_chown_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_lchown_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_lchmod_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_lutimes_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_statfs_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fdatasync_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fchmod_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fchown_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_futimes_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_read_file_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_write_file_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_stat_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readdir_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readdir_names_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readdir_recursive_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_utimes_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_mkdir_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_rm_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_unlink_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_rename_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_copy_file_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_realpath_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_mkdtemp_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_mkstemp_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_open_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_read_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_read_target_len() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_read_store() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_write_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_close_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fstat_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fsync_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fdatasync_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_ftruncate_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fchmod_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_truncate_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_access_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_symlink_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_readlink_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_chmod_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_cp_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_link_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_chown_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_lchown_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_lchmod_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_lutimes_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_statfs_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_fchown_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_futimes_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_watch_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_watch_poll() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_watch_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_spawn_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_exec_file_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_spawn() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_stdin_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_stdin_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_kill() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_release() {}
    #[deno_core::op2(fast)]
    pub fn op_node_child_set_unref() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_random_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_random_bytes_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_asymmetric() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_asymmetric_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_random_uuid() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_random_int() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hash_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hmac_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hash_update() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hash_digest() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hash_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hash_clone() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_pbkdf2_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_pbkdf2_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_timing_safe_equal() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_scrypt_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_scrypt_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hkdf_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_hkdf_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_update() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_final() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_set_padding() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_set_aad() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_set_plaintext_length() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_set_tag() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_auth_tag() {}
    #[deno_core::op2(fast)]
    pub fn op_node_crypto_cipher_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_gzip_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_gunzip_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_deflate_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_inflate_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_deflate_raw_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_inflate_raw_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_unzip_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_crc32() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_gzip_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_gunzip_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_deflate_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_inflate_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_deflate_raw_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_inflate_raw_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_unzip_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_brotli_compress_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_brotli_decompress_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_brotli_compress_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_brotli_decompress_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_zstd_compress_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_zstd_decompress_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_zstd_compress_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_zstd_decompress_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_stream_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_stream_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_stream_finish() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_stream_flush() {}
    #[deno_core::op2(fast)]
    pub fn op_node_zlib_stream_destroy() {}
    #[deno_core::op2(fast)]
    pub fn op_node_timer_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_timer_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_node_timer_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_proxy() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_promise() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_mark_promise_as_handled() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_attach_promise_reaction() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_attach_promise_reaction_derived() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_set_trace_sigint() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_trace_sigint_pending() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_map_iterator() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_set_iterator() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_module_namespace_object() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_async_function() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_generator_function() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_generator_object() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_arguments_object() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_is_native_error() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_proxy_target() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_proxy_handler() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_promise_state() {}
    #[deno_core::op2(fast)]
    pub fn op_node_util_promise_result() {}
    #[deno_core::op2(fast)]
    pub fn op_node_web_fetch_start() {}
    #[deno_core::op2(fast)]
    pub fn op_node_web_fetch_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_web_fetch_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tty_isatty() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tty_window_size() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tty_set_raw_mode() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tty_restore_all_raw_modes() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tty_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tty_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_create() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_ip_family() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_lookup() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_bind() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_address() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_disconnect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_option() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_membership() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_source_specific_membership() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_send() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_try_send() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dgram_recv() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_is_ip() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_ip_in_subnet() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_ip_in_range() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_tcp_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_unix_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_end() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_destroy() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_reset() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_set_nodelay() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_set_keepalive() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_socket_address() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_tcp_listen() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_unix_listen() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_server_accept() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_server_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_net_server_address() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_root_certificates() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_upgrade() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_listen() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_accept() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_end() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_server_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_alpn_protocol() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_authorized() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_protocol() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_socket_address() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_server_address() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_peer_certificate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_peer_certificate_chain() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_cipher() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_session() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_is_session_reused() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_servername() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_ephemeral_key_info() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_get_own_certificate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_parse_certificate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_tls_validate_secure_context() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dns_lookup() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dns_lookup_service() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dns_get_servers() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dns_udp_query() {}
    #[deno_core::op2(fast)]
    pub fn op_node_dns_cancel_query() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_resolve() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_load() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_can_create_require() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_allow_facade() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_prepare_require_esm() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_finish_require_esm() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_eval_function() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_evict_authorized() {}
    #[deno_core::op2(fast)]
    pub fn op_npm_cjs_is_trusted_local_caller() {}
    #[deno_core::op2(fast)]
    pub fn op_node_module_strip_types() {}
    deno_core::extension!(vaeljs_node_compat, ops = [op_node_load_lazy_group, op_node_sea_is_sea, op_node_sea_get_asset_keys, op_node_sea_get_raw_asset, op_node_sea_asset_length, op_node_test_managed, op_node_test_on_entry_done, op_node_v8_heap, op_node_vm_check, op_node_vm_run, op_node_vm_compile_function, op_node_vm_call, op_node_v8_spaces, op_node_v8_code, op_node_v8_clone, op_node_v8_reader, op_node_v8_writer, op_node_load_worker_host, op_node_path_info, op_node_path_join, op_node_path_resolve, op_node_path_normalize, op_node_path_relative, op_node_path_dirname, op_node_path_basename, op_node_path_extname, op_node_path_parse, op_node_path_format, op_node_path_is_absolute, op_node_path_matches_glob, op_node_path_to_namespaced_path, op_node_os_info, op_node_os_type, op_node_os_machine, op_node_os_homedir, op_node_os_tmpdir, op_node_os_hostname, op_node_os_available_parallelism, op_node_os_release, op_node_os_dev_null, op_node_os_user_info, op_node_os_network_interfaces, op_node_os_cpus, op_node_os_totalmem, op_node_os_freemem, op_node_os_available_memory, op_node_os_uptime, op_node_os_loadavg, op_node_os_version, op_node_os_get_priority, op_node_os_set_priority, op_node_process_info, op_node_process_exec_path, op_node_process_write_stdout, op_node_process_write_stderr, op_node_process_cwd, op_node_process_chdir, op_node_process_env_get, op_node_process_env_get_one, op_node_process_env_gate, op_node_process_env_list_gate, op_node_process_env_set, op_node_process_env_delete, op_node_process_env_entries, op_node_process_hrtime_nanos, op_node_process_hrtime_millis, op_node_process_event_loop_idle_millis, op_node_process_epoch_millis, op_node_process_getuid, op_node_process_geteuid, op_node_process_getgid, op_node_process_getegid, op_node_process_getgroups, op_node_process_get_exit_code, op_node_process_set_exit_code, op_node_process_exit, op_node_process_hrtime_parts, op_node_process_env_version, op_node_process_ppid, op_node_process_pid, op_node_process_argv, op_node_process_argv0, op_node_process_exec_argv, op_node_process_umask, op_node_process_kill, op_node_process_setuid, op_node_process_setuid_by_name, op_node_process_seteuid, op_node_process_setgid, op_node_process_setgid_by_name, op_node_process_setegid, op_node_process_setgroups, op_node_process_initgroups, op_node_process_resource_usage, op_node_process_rss, op_node_process_abort, op_node_process_thread_cpu_usage, op_node_process_constrained_memory, op_node_process_dispatch_unhandled, op_node_process_read_stdin, op_node_process_write_stdout_string, op_node_process_write_stderr_string, op_node_process_register_lifecycle, op_node_process_signal_subscribe, op_node_process_signal_unsubscribe, op_node_reject_sab, op_node_buffer_encode, op_node_buffer_encode_utf16, op_node_buffer_compare, op_node_buffer_decode, op_node_buffer_decode_base64_bounded, op_node_buffer_byte_length, op_node_buffer_is_utf8, op_node_buffer_is_ascii, op_node_url_file_to_path, op_node_url_file_to_path_buffer, op_node_url_path_to_file, op_node_url_domain_to_ascii, op_node_url_domain_to_unicode, op_node_fs_read_file_sync, op_node_fs_permission_gate, op_node_fs_permission_gate_fd, op_node_fs_write_file_sync, op_node_fs_exists_sync, op_node_fs_stat_sync, op_node_fs_stat_sync_flat, op_node_fs_stat_async_flat, op_node_fs_readdir_names_sync, op_node_fs_readdir_sync, op_node_fs_readdir_recursive_sync, op_node_fs_utimes_sync, op_node_fs_mkdir_sync, op_node_fs_rm_sync, op_node_fs_unlink_sync, op_node_fs_rename_sync, op_node_fs_copy_file_sync, op_node_fs_realpath_sync, op_node_fs_mkdtemp_sync, op_node_fs_mkstemp_sync, op_node_fs_open_constants, op_node_fs_open_sync, op_node_fs_read_sync, op_node_fs_write_sync, op_node_fs_close_sync, op_node_fs_fstat_sync, op_node_fs_fsync_sync, op_node_fs_ftruncate_sync, op_node_fs_truncate_sync, op_node_fs_access_sync, op_node_fs_symlink_sync, op_node_fs_readlink_sync, op_node_fs_chmod_sync, op_node_fs_cp_sync, op_node_fs_link_sync, op_node_fs_chown_sync, op_node_fs_lchown_sync, op_node_fs_lchmod_sync, op_node_fs_lutimes_sync, op_node_fs_statfs_sync, op_node_fs_fdatasync_sync, op_node_fs_fchmod_sync, op_node_fs_fchown_sync, op_node_fs_futimes_sync, op_node_fs_read_file_async, op_node_fs_write_file_async, op_node_fs_stat_async, op_node_fs_readdir_async, op_node_fs_readdir_names_async, op_node_fs_readdir_recursive_async, op_node_fs_utimes_async, op_node_fs_mkdir_async, op_node_fs_rm_async, op_node_fs_unlink_async, op_node_fs_rename_async, op_node_fs_copy_file_async, op_node_fs_realpath_async, op_node_fs_mkdtemp_async, op_node_fs_mkstemp_async, op_node_fs_open_async, op_node_fs_read_async, op_node_fs_read_target_len, op_node_fs_read_store, op_node_fs_write_async, op_node_fs_close_async, op_node_fs_fstat_async, op_node_fs_fsync_async, op_node_fs_fdatasync_async, op_node_fs_ftruncate_async, op_node_fs_fchmod_async, op_node_fs_truncate_async, op_node_fs_access_async, op_node_fs_symlink_async, op_node_fs_readlink_async, op_node_fs_chmod_async, op_node_fs_cp_async, op_node_fs_link_async, op_node_fs_chown_async, op_node_fs_lchown_async, op_node_fs_lchmod_async, op_node_fs_lutimes_async, op_node_fs_statfs_async, op_node_fs_fchown_async, op_node_fs_futimes_async, op_node_fs_watch_create, op_node_fs_watch_poll, op_node_fs_watch_close, op_node_child_spawn_sync, op_node_child_exec_file_async, op_node_child_spawn, op_node_child_read, op_node_child_stdin_write, op_node_child_stdin_close, op_node_child_wait, op_node_child_kill, op_node_child_release, op_node_child_set_unref, op_node_crypto_random_bytes, op_node_crypto_random_bytes_async, op_node_crypto_asymmetric, op_node_crypto_asymmetric_async, op_node_crypto_random_uuid, op_node_crypto_random_int, op_node_crypto_hash_create, op_node_crypto_hmac_create, op_node_crypto_hash_update, op_node_crypto_hash_digest, op_node_crypto_hash_close, op_node_crypto_hash_clone, op_node_crypto_pbkdf2_sync, op_node_crypto_pbkdf2_async, op_node_crypto_timing_safe_equal, op_node_crypto_scrypt_sync, op_node_crypto_scrypt_async, op_node_crypto_hkdf_sync, op_node_crypto_hkdf_async, op_node_crypto_cipher_create, op_node_crypto_cipher_update, op_node_crypto_cipher_final, op_node_crypto_cipher_set_padding, op_node_crypto_cipher_set_aad, op_node_crypto_cipher_set_plaintext_length, op_node_crypto_cipher_set_tag, op_node_crypto_cipher_auth_tag, op_node_crypto_cipher_close, op_node_zlib_gzip_sync, op_node_zlib_gunzip_sync, op_node_zlib_deflate_sync, op_node_zlib_inflate_sync, op_node_zlib_deflate_raw_sync, op_node_zlib_inflate_raw_sync, op_node_zlib_unzip_sync, op_node_zlib_crc32, op_node_zlib_gzip_async, op_node_zlib_gunzip_async, op_node_zlib_deflate_async, op_node_zlib_inflate_async, op_node_zlib_deflate_raw_async, op_node_zlib_inflate_raw_async, op_node_zlib_unzip_async, op_node_zlib_brotli_compress_sync, op_node_zlib_brotli_decompress_sync, op_node_zlib_brotli_compress_async, op_node_zlib_brotli_decompress_async, op_node_zlib_zstd_compress_sync, op_node_zlib_zstd_decompress_sync, op_node_zlib_zstd_compress_async, op_node_zlib_zstd_decompress_async, op_node_zlib_stream_create, op_node_zlib_stream_write, op_node_zlib_stream_finish, op_node_zlib_stream_flush, op_node_zlib_stream_destroy, op_node_timer_create, op_node_timer_wait, op_node_timer_cancel, op_node_util_is_proxy, op_node_util_is_promise, op_node_util_mark_promise_as_handled, op_node_util_attach_promise_reaction, op_node_util_attach_promise_reaction_derived, op_node_util_set_trace_sigint, op_node_util_trace_sigint_pending, op_node_util_is_map_iterator, op_node_util_is_set_iterator, op_node_util_is_module_namespace_object, op_node_util_is_async_function, op_node_util_is_generator_function, op_node_util_is_generator_object, op_node_util_is_arguments_object, op_node_util_is_native_error, op_node_util_proxy_target, op_node_util_proxy_handler, op_node_util_promise_state, op_node_util_promise_result, op_node_web_fetch_start, op_node_web_fetch_read, op_node_web_fetch_cancel, op_node_tty_isatty, op_node_tty_window_size, op_node_tty_set_raw_mode, op_node_tty_restore_all_raw_modes, op_node_tty_read, op_node_tty_write, op_node_dgram_create, op_node_dgram_close, op_node_dgram_ip_family, op_node_dgram_lookup, op_node_dgram_bind, op_node_dgram_address, op_node_dgram_connect, op_node_dgram_disconnect, op_node_dgram_option, op_node_dgram_membership, op_node_dgram_source_specific_membership, op_node_dgram_send, op_node_dgram_try_send, op_node_dgram_recv, op_node_net_is_ip, op_node_net_ip_in_subnet, op_node_net_ip_in_range, op_node_net_tcp_connect, op_node_net_unix_connect, op_node_net_socket_read, op_node_net_socket_write, op_node_net_socket_end, op_node_net_socket_destroy, op_node_net_socket_reset, op_node_net_socket_set_nodelay, op_node_net_socket_set_keepalive, op_node_net_socket_address, op_node_net_tcp_listen, op_node_net_unix_listen, op_node_net_server_accept, op_node_net_server_close, op_node_net_server_address, op_node_tls_root_certificates, op_node_tls_connect, op_node_tls_upgrade, op_node_tls_listen, op_node_tls_accept, op_node_tls_read, op_node_tls_write, op_node_tls_end, op_node_tls_close, op_node_tls_server_close, op_node_tls_get_alpn_protocol, op_node_tls_get_authorized, op_node_tls_get_protocol, op_node_tls_socket_address, op_node_tls_server_address, op_node_tls_get_peer_certificate, op_node_tls_get_peer_certificate_chain, op_node_tls_get_cipher, op_node_tls_get_session, op_node_tls_is_session_reused, op_node_tls_get_servername, op_node_tls_get_ephemeral_key_info, op_node_tls_get_own_certificate, op_node_tls_parse_certificate, op_node_tls_validate_secure_context, op_node_dns_lookup, op_node_dns_lookup_service, op_node_dns_get_servers, op_node_dns_udp_query, op_node_dns_cancel_query, op_npm_cjs_resolve, op_npm_cjs_load, op_npm_cjs_can_create_require, op_npm_cjs_allow_facade, op_npm_cjs_prepare_require_esm, op_npm_cjs_finish_require_esm, op_npm_cjs_eval_function, op_npm_cjs_evict_authorized, op_npm_cjs_is_trusted_local_caller, op_node_module_strip_types]);
}

mod stub_45 {
    #[deno_core::op2(fast)]
    pub fn op_node_quic_listen() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_listen_on() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_connect_on() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_event() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_open_stream() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_end() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_reset() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_stop_sending() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_send_datagram() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_session_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_session_destroy() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_endpoint_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_endpoint_destroy() {}
    #[deno_core::op2(fast)]
    pub fn op_node_quic_stats() {}
    deno_core::extension!(vaeljs_node_quic, ops = [op_node_quic_listen, op_node_quic_listen_on, op_node_quic_connect, op_node_quic_connect_on, op_node_quic_event, op_node_quic_open_stream, op_node_quic_write, op_node_quic_end, op_node_quic_read, op_node_quic_reset, op_node_quic_stop_sending, op_node_quic_send_datagram, op_node_quic_session_close, op_node_quic_session_destroy, op_node_quic_endpoint_close, op_node_quic_endpoint_destroy, op_node_quic_stats]);
}

mod stub_46 {
    #[deno_core::op2(fast)]
    pub fn op_node_sqlite_open() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sqlite() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sqlite_function() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sqlite_aggregate() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sqlite_authorizer() {}
    #[deno_core::op2(fast)]
    pub fn op_node_sqlite_backup() {}
    deno_core::extension!(vaeljs_node_sqlite, ops = [op_node_sqlite_open, op_node_sqlite, op_node_sqlite_function, op_node_sqlite_aggregate, op_node_sqlite_authorizer, op_node_sqlite_backup]);
}

mod stub_47 {
    #[deno_core::op2(fast)]
    pub fn op_node_fs_is_npm_path() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_npm_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_npm_read_async() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_npm_stat() {}
    #[deno_core::op2(fast)]
    pub fn op_node_fs_npm_readdir() {}
    deno_core::extension!(vaeljs_node_npm_fs, ops = [op_node_fs_is_npm_path, op_node_fs_npm_read, op_node_fs_npm_read_async, op_node_fs_npm_stat, op_node_fs_npm_readdir]);
}

mod stub_48 {
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_suffix() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_check_access() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_open() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_symbol() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_call() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_read() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_export_bytes() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_to_string() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_to_array_buffer() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_get_raw_pointer() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_register_callback() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_unregister_callback() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_callback_check() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_callback_ref() {}
    #[deno_core::op2(fast)]
    pub fn op_node_ffi_callback_unref() {}
    deno_core::extension!(vaeljs_node_ffi, ops = [op_node_ffi_suffix, op_node_ffi_check_access, op_node_ffi_open, op_node_ffi_close, op_node_ffi_symbol, op_node_ffi_call, op_node_ffi_read, op_node_ffi_write, op_node_ffi_export_bytes, op_node_ffi_to_string, op_node_ffi_to_array_buffer, op_node_ffi_get_raw_pointer, op_node_ffi_register_callback, op_node_ffi_unregister_callback, op_node_ffi_callback_check, op_node_ffi_callback_ref, op_node_ffi_callback_unref]);
}

mod stub_49 {
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_spawn() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_post() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_recv() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_recv_message() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_wait_message() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_release() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_rollback() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_hold() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_terminate() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_set_ref() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_parent_post() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_parent_try_recv() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_parent_wait() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_parent_close() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_env_set() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_env_delete() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_env_get() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_mark_uncloneable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_mark_untransferable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_is_untransferable() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_worker_uncaught() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_broadcast_subscribe() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_broadcast_has_remote() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_broadcast_post() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_broadcast_next() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_broadcast_receive() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_broadcast_close() {}
    deno_core::extension!(vaeljs_worker_threads, ops = [op_vael_worker_spawn, op_vael_worker_post, op_vael_worker_recv, op_vael_worker_wait, op_vael_worker_recv_message, op_vael_worker_wait_message, op_vael_worker_release, op_vael_worker_rollback, op_vael_worker_hold, op_vael_worker_terminate, op_vael_worker_set_ref, op_vael_worker_parent_post, op_vael_worker_parent_try_recv, op_vael_worker_parent_wait, op_vael_worker_parent_close, op_vael_worker_env_set, op_vael_worker_env_delete, op_vael_worker_env_get, op_vael_worker_mark_uncloneable, op_vael_worker_mark_untransferable, op_vael_worker_is_untransferable, op_vael_worker_uncaught, op_vael_broadcast_subscribe, op_vael_broadcast_has_remote, op_vael_broadcast_post, op_vael_broadcast_next, op_vael_broadcast_receive, op_vael_broadcast_close]);
}

mod stub_50 {
    #[deno_core::op2(fast)]
    pub fn op_node_http2_connect() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_session_next() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_session_ping() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_session_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_session_destroy() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_request() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_next() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_stream_terminal() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_write_reserve() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_write() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_write_cancel() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_end() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_consume() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_stream_release() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_listen() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_next() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_close() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_goaway() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_window() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_respond() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_informational() {}
    #[deno_core::op2(fast)]
    pub fn op_node_http2_server_trailers() {}
    deno_core::extension!(vaeljs_node_http2, ops = [op_node_http2_connect, op_node_http2_session_next, op_node_http2_session_ping, op_node_http2_session_close, op_node_http2_session_destroy, op_node_http2_request, op_node_http2_stream_next, op_node_http2_server_stream_terminal, op_node_http2_stream_write_reserve, op_node_http2_stream_write, op_node_http2_stream_write_cancel, op_node_http2_stream_end, op_node_http2_stream_close, op_node_http2_stream_consume, op_node_http2_stream_release, op_node_http2_server_listen, op_node_http2_server_next, op_node_http2_server_close, op_node_http2_server_goaway, op_node_http2_server_window, op_node_http2_server_respond, op_node_http2_server_informational, op_node_http2_server_trailers]);
}

mod stub_51 {
    #[deno_core::op2(fast)]
    pub fn op_vael_host_call_sync() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_host_call_async() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_host_gate() {}
    #[deno_core::op2(fast)]
    pub fn op_vael_host_export_allowed() {}
    deno_core::extension!(vaeljs_host_plugin, ops = [op_vael_host_call_sync, op_vael_host_call_async, op_vael_host_gate, op_vael_host_export_allowed]);
}

/// Stub extensions in canonical runtime order for snapshot creation.
pub fn vaeljs_snapshot_stub_extensions() -> Vec<deno_core::Extension> {
    vec![
        stub_0::vaeljs_builtins_lazy::init(),
        stub_1::vaeljs_age::init(),
        stub_2::vaeljs_assert::init(),
        stub_3::vaeljs_cron::init(),
        stub_4::vaeljs_crypto::init(),
        stub_5::vaeljs_crypto_blake::init(),
        stub_6::vaeljs_crypto_cipher::init(),
        stub_7::vaeljs_crypto_hash::init(),
        stub_8::vaeljs_crypto_shamir::init(),
        stub_9::vaeljs_fs::init(),
        stub_10::vaeljs_fs_acl::init(),
        stub_11::vaeljs_os::init(),
        stub_12::vaeljs_path::init(),
        stub_13::vaeljs_ssh::init(),
        stub_14::vaeljs_stdio::init(),
        stub_15::vaeljs_uuid::init(),
        stub_16::vaeljs_web_platform::init(),
        stub_17::vaeljs_permissions_api::init(),
        stub_18::vaeljs_archive::init(),
        stub_19::vaeljs_keepass::init(),
        stub_20::vaeljs_db::init(),
        stub_21::vaeljs_db_migrate::init(),
        stub_22::vaeljs_dotenv::init(),
        stub_23::vaeljs_config::init(),
        stub_24::vaeljs_env::init(),
        stub_25::vaeljs_ansi_fmt_env::init(),
        stub_26::vaeljs_ansi::init(),
        stub_27::vaeljs_fmt::init(),
        stub_28::vaeljs_exec::init(),
        stub_29::vaeljs_fetch::init(),
        stub_30::vaeljs_s3::init(),
        stub_31::vaeljs_html::init(),
        stub_32::vaeljs_http::init(),
        stub_33::vaeljs_resilience_clock::init(),
        stub_34::vaeljs_template::init(),
        stub_35::vaeljs_unix::init(),
        stub_36::vaeljs_linux::init(),
        stub_37::vaeljs_darwin::init(),
        stub_38::vaeljs_darwin_plist::init(),
        stub_39::vaeljs_freebsd::init(),
        stub_40::vaeljs_os_facades::init(),
        stub_41::vaeljs_platform_gate::init(),
        stub_42::vaeljs_win32::init(),
        stub_43::vaeljs_win32_pe::init(),
        stub_44::vaeljs_node_compat::init(),
        stub_45::vaeljs_node_quic::init(),
        stub_46::vaeljs_node_sqlite::init(),
        stub_47::vaeljs_node_npm_fs::init(),
        stub_48::vaeljs_node_ffi::init(),
        stub_49::vaeljs_worker_threads::init(),
        stub_50::vaeljs_node_http2::init(),
        stub_51::vaeljs_host_plugin::init(),
        deno_core::Extension {
            name: "vaeljs_host_io",
            ..Default::default()
        },
    ]
}
