cmake_minimum_required(VERSION 3.20)
project(qkflash_at32f405 C ASM)
set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
get_filename_component(REPO_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
set(AT32_BSP_ROOT "${REPO_ROOT}/build/at32f405-bsp" CACHE PATH "AT32F402/F405 BSP v2.1.6")
set(DRIVER_ROOT "${AT32_BSP_ROOT}/libraries/drivers")
set(CMSIS_ROOT "${AT32_BSP_ROOT}/libraries/cmsis/cm4")
set(DEVICE_ROOT "${CMSIS_ROOT}/device_support")
set(USB_ROOT "${AT32_BSP_ROOT}/middlewares")
foreach(required "${DEVICE_ROOT}/at32f402_405.h" "${DRIVER_ROOT}/src/at32f402_405_qspi.c" "${USB_ROOT}/usb_drivers/src/usbd_core.c" "${USB_ROOT}/usbd_class/winusb/winusb_class.c")
  if(NOT EXISTS "${required}")
    message(FATAL_ERROR "AT32 BSP incomplete: ${required}")
  endif()
endforeach()
set(CPU_FLAGS -mcpu=cortex-m4 -mthumb -mfpu=fpv4-sp-d16 -mfloat-abi=hard)
set(DRIVERS
  ${DRIVER_ROOT}/src/at32f402_405_adc.c ${DRIVER_ROOT}/src/at32f402_405_crm.c
  ${DRIVER_ROOT}/src/at32f402_405_crc.c
  ${DRIVER_ROOT}/src/at32f402_405_dma.c ${DRIVER_ROOT}/src/at32f402_405_flash.c
  ${DRIVER_ROOT}/src/at32f402_405_gpio.c ${DRIVER_ROOT}/src/at32f402_405_misc.c
  ${DRIVER_ROOT}/src/at32f402_405_pwc.c ${DRIVER_ROOT}/src/at32f402_405_qspi.c
  ${DRIVER_ROOT}/src/at32f402_405_scfg.c ${DRIVER_ROOT}/src/at32f402_405_usart.c
  ${DRIVER_ROOT}/src/at32f402_405_usb.c ${DRIVER_ROOT}/src/at32f402_405_wdt.c)
set(USB_CORE_SOURCES
  ${USB_ROOT}/usb_drivers/src/usb_core.c ${USB_ROOT}/usb_drivers/src/usbd_core.c
  ${USB_ROOT}/usb_drivers/src/usbd_int.c ${USB_ROOT}/usb_drivers/src/usbd_sdr.c)
set(WINUSB_SOURCES ${USB_CORE_SOURCES}
  ${USB_ROOT}/usbd_class/winusb/winusb_class.c ${USB_ROOT}/usbd_class/winusb/winusb_desc.c)
set(COMMON_INCLUDES include ${REPO_ROOT}/common ${DRIVER_ROOT}/inc
  ${CMSIS_ROOT}/core_support ${DEVICE_ROOT} ${USB_ROOT}/usb_drivers/inc
  ${USB_ROOT}/usbd_class/winusb)
set(PLATFORM_COMMON src/clock.c src/board.c src/boot_control.c src/debug_uart.c
  src/syscalls.c ${DEVICE_ROOT}/system_at32f402_405.c
  ${DEVICE_ROOT}/startup/gcc/startup_at32f402_405.s ${DRIVERS}
  ${REPO_ROOT}/common/np_protocol_v3.c)
function(configure_at32_target target linker)
  target_include_directories(${target} PRIVATE ${COMMON_INCLUDES})
  target_compile_definitions(${target} PRIVATE AT32F405CCT7 USE_STDPERIPH_DRIVER)
  target_compile_options(${target} PRIVATE ${CPU_FLAGS} -ffunction-sections -fdata-sections -fno-common -Wall -Wextra -Werror -Wno-unused-parameter $<$<COMPILE_LANGUAGE:C>:-Os> $<$<COMPILE_LANGUAGE:C>:-include> $<$<COMPILE_LANGUAGE:C>:stddef.h>)
  target_link_options(${target} PRIVATE ${CPU_FLAGS} -L${CMAKE_CURRENT_SOURCE_DIR}/linker -T${CMAKE_CURRENT_SOURCE_DIR}/linker/${linker} --specs=nano.specs --specs=nosys.specs -Wl,--gc-sections -Wl,--print-memory-usage -Wl,-Map=${CMAKE_CURRENT_BINARY_DIR}/${target}.map)
  target_link_libraries(${target} PRIVATE c m gcc)
  add_custom_command(TARGET ${target} POST_BUILD
    COMMAND ${CMAKE_OBJCOPY} -O ihex $<TARGET_FILE:${target}> ${CMAKE_CURRENT_BINARY_DIR}/${target}.hex
    COMMAND ${CMAKE_OBJCOPY} -O binary $<TARGET_FILE:${target}> ${CMAKE_CURRENT_BINARY_DIR}/${target}.bin
    COMMAND ${CMAKE_SIZE} $<TARGET_FILE:${target}>)
endfunction()
set(APP_SOURCES ${PLATFORM_COMMON} ${WINUSB_SOURCES} src/usb_device.c src/main.c
  src/qspi_mem.c src/flash_engine.c src/firmware_update.c src/protocol_engine.c)
add_executable(qkflash_at32_app_a ${APP_SOURCES})
target_compile_definitions(qkflash_at32_app_a PRIVATE NP_AT32_APP_A)
configure_at32_target(qkflash_at32_app_a app_a.ld)
add_executable(qkflash_at32_app_b ${APP_SOURCES})
target_compile_definitions(qkflash_at32_app_b PRIVATE NP_AT32_APP_B)
configure_at32_target(qkflash_at32_app_b app_b.ld)
add_executable(qkflash_at32_bootloader ${PLATFORM_COMMON} bootloader/main.c)
target_include_directories(qkflash_at32_bootloader PRIVATE bootloader)
target_compile_definitions(qkflash_at32_bootloader PRIVATE NP_AT32_BOOTLOADER)
configure_at32_target(qkflash_at32_bootloader bootloader.ld)
